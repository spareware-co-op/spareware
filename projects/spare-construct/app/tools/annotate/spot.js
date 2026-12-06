// Tool: Spot Elevation and Spot Coordinate.

import { register } from '../../core/registry.js';
import { C, api, modelUrl, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { claimedByOther, heldClaim, hint, queueDraw, toModel } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedMm } from '../../core/placement.js';
import { typedLength } from '../architecture/grid.js';
import { modelLevels } from '../project/levels.js';
import { viewing } from '../views/sectionview.js';
import { mmOf, typedPoint } from './detail.js';

// --- Spot elevations and spot coordinates ---
// A spot (construct-dimensions' FORMAT.md, and the commands `spot.*` in construct-api's
// `cloud/spots.rs`) belongs to one view and stands on a floor, a roof or a stair. A spot elevation
// shows the height of its host's top at its point, from a level or from the project datum; a spot
// coordinate shows that point's north and east, from the document's survey point. What it shows is
// never stored and never worked out here: the server works it out each time the view's spots are
// asked for (`GET .../views/<view>/spots`), from the host, the level and the survey point as the
// log's head has them, so a spot follows its host when that changes. Where something cannot be read
// (the host or the level was deleted, the point is no longer over the host) the server says so, by
// name, and this page writes every warning a spot has beside its mark and in its palette: a spot
// elevation then has no value, and a spot coordinate keeps its north and east, which its point still
// gives. In a section or an elevation a spot with no height there is drawn at its place across, on
// the project's zero, so it can still be picked and deleted. A view that hides the spot dimensions
// category is listed with no spots, so none is drawn.
//
// In a plan, the tool in hand places a spot where a floor, a roof or a stair is clicked. In a section
// or an elevation opened in the plan pane, the Annotate tab's buttons arm a spot instead (choosing a
// tool would leave the view), and a click on a floor, a roof or a stair the server drew places it
// across the drawing, as do the host and the place across typed in the palette (a server without its
// geometry engine draws no picture to click): the server stands it on the first point of the host
// behind that place, the way the view looks. A picked spot moves by its typed point (or its place
// across a section), reads from another level, and Delete removes it. The spot coordinate tool's
// options set the survey point (`spot.survey`).

// listing: the server's answer for the view (null until it has come); wanted: the view it is for;
// armed: the kind of spot a click in an opened section or elevation places, or null; level: the level
// a new spot elevation reads from (null: the project datum).
const SP = { wanted: null, listing: null, applied: 0, fetches: 0, timer: null, armed: null, level: null };
C.spots = SP; // the browser test reads this

const KIND_OF_TOOL = { 'spot-elevation': 'elevation', 'spot-coordinate': 'coordinate' };
const HOSTS = ['floor', 'roof', 'stair'];
const LABEL = { elevation: 'Spot elevation', coordinate: 'Spot coordinate' };

DTOOLS.architecture.push(
  ['spot-elevation', 'Spot Elevation', 'spot', 'Click a floor, roof or stair where its height is wanted.'],
  ['spot-coordinate', 'Spot Coordinate', 'spot', 'Click a floor, roof or stair where its north and east are wanted.'],
);
TOOLNAME['spot-elevation'] = 'spot elevation';
TOOLNAME['spot-coordinate'] = 'spot coordinate';
Object.assign(WORDS, {
  'spot.create': 'placed a spot',
  'spot.move': 'moved a spot',
  'spot.level': 'changed the level a spot reads from',
  'spot.delete': 'deleted a spot',
  'spot.survey': 'set the survey point',
});
Object.assign(STEP_WORDS, {
  'spot.create': 'placing a spot',
  'spot.move': 'moving a spot',
  'spot.level': 'changing the level a spot reads from',
  'spot.delete': 'deleting a spot',
  'spot.survey': 'setting the survey point',
});

/** The view whose spots the page holds: the section or elevation open in the plan pane, else the open plan, or null. */
const spotView = () => (viewing() ? S.view.slice('sec-'.length) : C.openView);
const spotKey = () => (C.model && spotView() ? `${C.model.id}/${spotView()}` : null);

/** The spot with this ID in the view's listing, or undefined. */
function spotOf(id) {
  if (!id || !SP.listing || SP.wanted !== spotKey()) return undefined;
  return SP.listing.spots.find((spot) => spot.id === id);
}

/** A stored angle (`angle:<units>`, 9 000 000 to a degree) as typed degrees. */
function angleText(stored) {
  const degrees = Number(String(stored).split(':').pop()) / 9000000;
  return `${String(Number(degrees.toFixed(7)))}°`;
}

// --- The view's spots, from the server ---

/**
 * An entry of the log arrived. The view's spots are asked for again when it can have changed them: a
 * spot or view command, an undo or a redo, or anything at all while the view holds a spot (a spot
 * reads a host and a level, which any edit may change) or before its first listing has come (that
 * answer may have been worked out before this entry). Only a listing held with no spot lets the
 * rest pass. Nothing else asks the server.
 */
function spotsChanged(entry) {
  if (!spotKey() || /^element[.](claim|release)$/.test(entry.cmd)) return;
  if (!/^(spot|view)[.]|^edit[.](undo|redo)$|^modify[.]delete$/.test(entry.cmd) && SP.listing && !SP.listing.spots.length) return;
  clearTimeout(SP.timer);
  SP.timer = setTimeout(loadSpots, 120);
}

function forgetSpots() {
  Object.assign(SP, { wanted: null, listing: null, armed: null, level: null });
  clearTimeout(SP.timer);
}

/** Asks the server for the view's spots, worked out at the log's head. */
async function loadSpots() {
  const key = spotKey();
  if (!key) return;
  SP.fetches += 1;
  const started = SP.fetches;
  let answer;
  try {
    answer = await api(`${modelUrl(C.model.id)}/views/${encodeURIComponent(spotView())}/spots`);
  } catch (error) {
    if (error.status !== 404) console.warn(`The spots couldn’t be read: ${error.message}`);
    answer = null;
  }
  if (!answer || spotKey() !== key || started < SP.applied) return;
  SP.applied = started;
  const had = spotOf(S.sel);
  SP.listing = answer;
  // The picked spot is gone (another person deleted it, or an undo took it back): nothing is picked.
  if (had && !spotOf(S.sel)) {
    S.sel = null;
    renderRibbon();
  }
  refreshSide();
  queueDraw();
}

// --- Drawing ---

/**
 * Where a spot is drawn on the pane: a plan's point as it is; in a section or an elevation its place
 * across, with its height up the sheet (the server's drawing writes y negated). One with no height
 * there (its host deleted or moved from under it) is drawn at its place across on the project's zero,
 * with its warnings, so it can still be picked and deleted.
 */
function drawnAt(spot) {
  if (spot.place) {
    const [x, y] = [mmOf(spot.place.x), mmOf(spot.place.y)];
    return viewing() ? [x, -y] : [x, y];
  }
  return viewing() && spot.across ? [mmOf(spot.across), 0] : null;
}

/** One spot: its mark, the server's words beside it and every warning under them, a disc to pick it by, a halo when picked. */
function spotSvg(spot, s) {
  const at = drawnAt(spot);
  if (!at) return '';
  const [x, y] = at;
  const r = 160 * s;
  let g;
  if (spot.kind === 'elevation') {
    // A triangle standing on the point, as a level's mark does.
    g = `<path class="ln ap" d="M${n0(x)} ${n0(y)}L${n0(x - r)} ${n0(y - 1.6 * r)}L${n0(x + r)} ${n0(y - 1.6 * r)}Z"/>`;
  } else {
    g = L([x - r, y], [x + r, y], 'ln ap') + L([x, y - r], [x, y + r], 'ln ap') + `<circle class="ln ap" fill="none" cx="${n0(x)}" cy="${n0(y)}" r="${n0(r * 0.6)}"/>`;
  }
  const lines = spot.text.map((line) => [line, 'dimt', 'value']);
  for (const warning of spot.warnings) lines.push([`! ${warning.words}`, 'dimt bad', 'warning']);
  if (!lines.length) lines.push(['! Nothing to show.', 'dimt bad', 'warning']);
  lines.forEach(([line, look, words], i) => {
    g += TX(x + 1.4 * r, y - 1.8 * r + i * 300 * s, s, esc(line), look, 220, 'start', ` data-spot-words="${words}"`);
  });
  // Picked by with the select tool only: with a tool in hand, a click near a spot still reaches the host under it.
  const picking = S.tool === 'select';
  g += `<circle cx="${n0(x)}" cy="${n0(y)}" r="${n0(2 * r)}" fill="transparent" stroke="none" pointer-events="${picking ? 'all' : 'none'}"/>`;
  const picked = S.sel === spot.id;
  if (picked) g += `<circle cx="${n0(x)}" cy="${n0(y)}" r="${n0(2 * r)}" fill="none" stroke="#1a73e8" stroke-opacity=".55" stroke-width="${n0(60 * s)}" pointer-events="none"/>`;
  const claim = claimedByOther(spot.id);
  if (claim) g += TX(x, y + 330 * s, s, `${esc(claim.name)} editing`, 'claimt', 260);
  return `<g class="spot-mark" data-spot="${esc(spot.id)}" data-spot-kind="${esc(spot.kind)}"${picked ? ' data-picked="yes"' : ''}${picking ? '' : ' pointer-events="none"'}>${g}</g>`;
}

/** Every spot of the view; the plan's drawing calls this, for a plan and for a section opened in it. */
function spotsSvg(scale) {
  if (!viewing()) SP.armed = null;
  const key = spotKey();
  if (SP.wanted !== key) {
    Object.assign(SP, { wanted: key, listing: null });
    if (key) loadSpots();
  }
  if (!key || !SP.listing) return '';
  return SP.listing.spots.map((spot) => spotSvg(spot, scale)).join('');
}

// --- Placing ---

/** Sends a new spot of `kind` on `host`, at `where` (`{ at }` in a plan, `{ across }` in a section). */
function placeSpot(kind, host, where) {
  const args = { spot: newId(kind === 'elevation' ? 'SE' : 'SC'), kind, view: spotView(), host, ...where };
  if (kind === 'elevation' && SP.level) args.level = SP.level;
  manage('spot.create', args, 'spot-new');
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The floor, roof or stair the plan draws under a click, or null. */
function hostInPlan(event) {
  const group = event.target.closest?.('g.element[data-id]');
  const piece = group && C.elements.get(group.dataset.id);
  return piece && HOSTS.includes(piece.el.kind) ? piece.el.id : null;
}

/** A click in a plan with a spot tool in hand. */
function placeInPlan(at, event) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a spot belongs to one view.');
    return;
  }
  const host = hostInPlan(event);
  if (!host) {
    say('Click a floor, a roof or a stair: a spot stands on one.');
    return;
  }
  placeSpot(KIND_OF_TOOL[S.tool], host, { at: typedPoint(snapped(at)) });
}

// In the pane, before the plan's own handlers: a press on a spot with the select tool picks it, and
// with a spot armed in an opened section or elevation, a press on a floor, roof or stair the server
// drew places one across the drawing.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || !event.target.closest?.('#pv-canvas svg')) return;
    const mark = event.target.closest('g.spot-mark');
    if (mark) {
      event.stopPropagation();
      select(mark.dataset.spot);
      return;
    }
    if (!SP.armed || !viewing()) return;
    event.stopPropagation();
    if (!canEdit()) {
      say('Open a model in your team’s WIP to add to it.');
      return;
    }
    const host = event.target.closest('[data-element]')?.dataset.element;
    if (!host || !HOSTS.includes(C.elements.get(host)?.el.kind)) {
      say('Click a floor, a roof or a stair the view shows: a spot stands on one.');
      return;
    }
    placeSpot(SP.armed, host, { across: typedMm(snapped(toModel(event))[0]) });
  },
  true,
);
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || !SP.armed) return;
  event.preventDefault(); // this Esc ends the placing alone
  SP.armed = null;
  $('#hint').innerHTML = hint();
  renderRibbon();
  refreshSide();
});

/** The Annotate tab's spot buttons while a section or an elevation is open: they arm a kind of spot, and a second press disarms it. */
ACT.stackspotarm = (button) => {
  if (!viewing()) return;
  SP.armed = SP.armed === button.dataset.a ? null : button.dataset.a;
  $('#hint').innerHTML = hint();
  renderRibbon();
  refreshSide();
};

function spotHint() {
  if (viewing() && SP.armed) return `<b>${LABEL[SP.armed]}:</b> click a floor, roof or stair in the drawing where it is wanted. Esc to stop.`;
  const kind = KIND_OF_TOOL[S.tool];
  if (!kind) return undefined;
  if (!C.openView) return `<b>${LABEL[kind]}:</b> open a plan view in the project browser first: a spot belongs to one view.`;
  return `<b>${LABEL[kind]}:</b> click a floor, roof or stair where it is wanted. Esc to stop.`;
}

// --- The palette ---

/** A select of the model's levels, with the project datum first (its value empty). */
function levelSelect(change, key, current, label) {
  const levels = modelLevels() ?? [];
  const options = [`<option value=""${current ? '' : ' selected'}>Project datum</option>`];
  for (const level of levels) options.push(`<option value="${esc(level.id)}"${level.id === current ? ' selected' : ''}>${esc(level.name)}</option>`);
  return `<select class="inp" data-chg="${change}" data-key="${key}" aria-label="${esc(label)}"${canEdit() ? '' : ' disabled'}>${options.join('')}</select>`;
}

/** The survey point's form: where it is in plan, the north and east there, and the angle to true north. */
function surveyHtml() {
  const survey = SP.listing?.survey;
  const field = (name, value, label) => `<input class="inp" size="9" data-spot-survey="${name}" data-key="spot-survey:${name}" value="${esc(value)}" aria-label="${label}">`;
  let html = '<table class="props" data-spot-survey-form>';
  html += prow('Survey point', `x ${field('x', survey ? typedLength(survey.at.x) : '0 mm', 'Survey point, x')} y ${field('y', survey ? typedLength(survey.at.y) : '0 mm', 'Survey point, y')}`);
  html += prow('North there', field('north', survey ? typedLength(survey.north) : '0 mm', 'North coordinate at the survey point'));
  html += prow('East there', field('east', survey ? typedLength(survey.east) : '0 mm', 'East coordinate at the survey point'));
  html += prow('True north', field('angle', survey ? angleText(survey.angle) : '0°', 'True north, anticlockwise from up the plan'), 'Anticlockwise from up the plan.');
  html += '</table>';
  html += `<div class="pad"><button class="btn sm" data-act="stackspotsurvey" data-key="spot-survey">Set the survey point</button></div>`;
  if (survey && !survey.set) html += '<p class="pad small faint" data-spot-survey-unset>Not set yet: spot coordinates read from the model’s origin, north and east zero.</p>';
  return html + problem('spot-survey');
}

/** The options while a spot tool is in hand, or a spot is armed in a section. */
function toolHtml(kind) {
  let html = typeSel('spot', LABEL[kind], `<b>New ${LABEL[kind].toLowerCase()}</b>`);
  if (!spotView()) return `${html}<p class="pad small faint" data-spot-tool="no-view">Open a plan view in the project browser first: a spot belongs to one view.</p>`;
  if (kind === 'elevation') {
    html += `<table class="props">${prow('Reads from', levelSelect('spotnewlevel', 'spot-new-level', SP.level, 'Level a new spot elevation reads from'))}</table>`;
    html += '<p class="pad small muted">Click a floor, roof or stair where its height is wanted. The server works the height out each time, from the host as it is now, and stores nothing of it.</p>';
  } else {
    html += '<p class="pad small muted">Click a floor, roof or stair where its north and east are wanted. The server works them out each time, from the survey point as it is now.</p>';
  }
  if (viewing()) html += acrossHtml();
  if (kind === 'coordinate') html += surveyHtml();
  return html + problem('spot-new');
}

/** In an opened section or elevation, a spot placed by its host and its place across the drawing, typed: as a click does, without one (the server draws no picture to click without its geometry engine). */
function acrossHtml() {
  const hosts = [...C.elements.values()]
    .map((piece) => piece.el)
    .filter((el) => HOSTS.includes(el.kind))
    .sort((a, b) => a.id.localeCompare(b.id));
  const options = hosts.map((el) => `<option value="${esc(el.id)}">${esc(el.name || el.id)}</option>`).join('');
  let html = '<table class="props" data-spot-across-form>';
  html += prow('Stands on', `<select class="inp" data-key="spot-new-host" aria-label="Floor, roof or stair the spot stands on">${options}</select>`);
  html += prow('Across', '<input class="inp" size="9" data-key="spot-new-across" aria-label="Place across the drawing" placeholder="5000 mm">', 'The first point of the host behind it, the way the view looks.');
  html += '</table><div class="pad"><button class="btn sm" data-act="stackspotplace" data-key="spot-place">Place</button></div>';
  return html;
}

/** What a picked spot says: the server's words, or why there are none, and its inputs. */
function propertiesHtml(spot) {
  const claim = heldClaim(spot.id);
  const off = canEdit() ? '' : ' disabled';
  let html = typeSel('spot', LABEL[spot.kind], `<b>${esc(spot.id)}</b>`);
  html += `<table class="props" data-spot="${esc(spot.id)}">${prow('Stands on', esc(spot.host))}`;
  if (spot.kind === 'elevation') html += prow('Reads from', levelSelect('spotlevel', `spot-level:${spot.id}`, spot.level, 'Level the spot reads from'));
  if (viewing()) {
    const across = spot.across ? typedLength(spot.across) : '';
    html += prow('Across', `<input class="inp" size="9" data-chg="spotacross" data-key="spot-across:${esc(spot.id)}" value="${esc(across)}" aria-label="Place across the drawing"${off}>`);
  } else {
    const input = (axis) => `<input class="inp" size="9" data-chg="spotat" data-key="spot-at:${axis}" value="${esc(typedLength(spot.at[axis]))}" aria-label="Point ${axis}"${off}>`;
    html += prow('Point', `x ${input('x')} y ${input('y')}`);
  }
  const why = `<ul class="pad" data-spot-warnings>${spot.warnings.map((w) => `<li class="note bad small" data-warning="${esc(w.kind)}">${esc(w.words)}</li>`).join('')}</ul>`;
  if (spot.text.length) {
    html += prow('Shows', spot.text.map((line) => `<div data-spot-text>${esc(line)}</div>`).join(''), spot.exact ? '' : 'Rounded once from the true value, which falls between two of the model’s grid steps.');
    if (spot.warnings.length) html += prow('Warnings', why);
  } else {
    html += prow('Shows', why);
  }
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it.</p>';
  return html + problem(`spot:${spot.id}`);
}

function spotPalette() {
  const kind = KIND_OF_TOOL[S.tool] ?? (viewing() ? SP.armed : null);
  if (kind && canEdit()) return toolHtml(kind);
  const spot = S.tool === 'select' ? spotOf(S.sel) : undefined;
  return spot ? propertiesHtml(spot) : undefined;
}

CHG.spotnewlevel = (input) => {
  SP.level = input.value || null;
};
CHG.spotlevel = (input) => {
  if (spotOf(S.sel)) manage('spot.level', { spot: S.sel, level: input.value || null }, `spot:${S.sel}`);
};
// A typed point is sent and the input let go of, so the palette is drawn again with the server's
// answer (it is not drawn again while a person types in it).
CHG.spotat = (input) => {
  if (!spotOf(S.sel)) return;
  const read = (axis) => $(`#pv-side input[data-key="spot-at:${axis}"]`).value;
  manage('spot.move', { spot: S.sel, at: { x: read('x'), y: read('y') } }, `spot:${S.sel}`);
  input.blur();
};
CHG.spotacross = (input) => {
  if (!spotOf(S.sel)) return;
  manage('spot.move', { spot: S.sel, across: input.value }, `spot:${S.sel}`);
  input.blur();
};
ACT.stackspotplace = () => {
  if (!viewing() || !SP.armed || !canEdit()) return;
  const host = $('#pv-side select[data-key="spot-new-host"]')?.value;
  if (!host) {
    say('There is no floor, roof or stair in the model for a spot to stand on.');
    return;
  }
  placeSpot(SP.armed, host, { across: $('#pv-side input[data-key="spot-new-across"]').value });
};
ACT.stackspotsurvey = () => {
  const read = (name) => $(`#pv-side input[data-spot-survey="${name}"]`).value;
  manage('spot.survey', { at: { x: read('x'), y: read('y') }, north: read('north'), east: read('east'), angle: read('angle') }, 'spot-survey');
};

// Delete removes the picked spot.
const deleteBelow = ACT.stackdelete;
ACT.stackdelete = () => {
  const spot = spotOf(S.sel);
  if (!spot) {
    deleteBelow();
    return;
  }
  if (!canEdit()) return;
  manage('spot.delete', { spot: spot.id }, `spot:${spot.id}`);
  S.sel = null;
  refresh();
};

// --- The ribbon ---

/** The two buttons in the Annotate tab's Dimension panel: tools in a plan, arming buttons in an opened section or elevation. */
function spotButtons(config) {
  const panel = config.tabs?.find((tab) => tab.id === 'ann')?.panels.find((p) => p.label === 'Dimension');
  if (!panel || panel.items.some((item) => item.a === 'architecture:spot-elevation' || item.act === 'stackspotarm')) return;
  for (const tool of Object.keys(KIND_OF_TOOL)) {
    const button = DT_('architecture', tool);
    if (viewing()) Object.assign(button, { act: 'stackspotarm', a: KIND_OF_TOOL[tool], pressed: SP.armed === KIND_OF_TOOL[tool] });
    panel.items.push(button);
  }
}

/** Delete for a picked spot. */
function spotRibbon(config) {
  const spot = spotOf(S.sel);
  if (!spot || !canEdit() || S.screen !== 'plan') return;
  config.contextual?.push({
    id: 'sel',
    key: `sel:${S.sel}`,
    group: 'Modify',
    label: 'Spot',
    panels: [
      { label: 'Spot', items: [{ label: 'Delete', icon: 'del', act: 'stackdelete', kbd: 'Delete' }] },
      { label: 'Selection', items: [{ label: 'Deselect', icon: 'x', act: 'deselect' }] },
    ],
  });
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'spot-elevation', discipline: 'architecture', order: 340, place: (at, event) => placeInPlan(at, event), test: 'Spot levels and coordinates' });
register.tools({ id: 'spot-coordinate', discipline: 'architecture', order: 341, place: (at, event) => placeInPlan(at, event), test: 'Spot levels and coordinates' });
register.ribbons({ id: 'spot-tools', order: 74, ribbon: (config) => spotButtons(config) });
register.ribbons({ id: 'spots', order: 1031, ribbon: (config) => spotRibbon(config) });
// Before the opened section's own hint and palette (order 5): an armed spot, a spot tool and a picked spot answer first.
register.hints({ id: 'spots', order: 4, hint: () => spotHint() });
register.palettes({ id: 'spots', order: 4, palette: () => spotPalette() });
register.layers({ id: 'spots', order: 43, over: (scale) => spotsSvg(scale) });
register.picks({ id: 'spots', order: 43, pick: 'g.spot-mark', key: 'spot', kind: 'spot' });
register.logs({ id: 'spots', order: 55, entry: (entry) => spotsChanged(entry) });
register.models({ id: 'spots', order: 85, forget: () => forgetSpots() });

export { SP };
