// Tool: Auto Dimension.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { hint, queueDraw } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedPoint } from './detail.js';

// --- Auto dimensions (piece A131) ---
// One step dimensions a wall's openings, walls side by side, or a run of grid lines, as one string
// (`dimension.auto`, construct-api's `cloud/dimensions/auto.rs`). The person picks walls (or a grid
// line), sets what the string takes in the tool's options, and clicks where the string goes; the
// server chooses the references, puts them in order, and writes one linear dimension bound to them,
// so it is drawn, picked, changed and undone as any other dimension (tools/architecture/dimension.js
// draws it from the view's listing). Here only a press is told apart: a wall, or a door, window or
// opening in one, picks that wall, and anything else picks nothing and says so. What to take, and a
// refusal (a curved, stacked or curtain wall; walls that do not run one way), is the server's.
//
// Along walls (`openings`): each wall's doors, windows and openings (their centres or edges), its
// ends, the walls that meet it (their faces, centres or reference lines) and, if asked, the grid
// lines across it. Across walls (`walls`): their faces, centres or reference lines, and the grid
// lines between. Across a grid line (`grid`): it and every straight grid line that runs with it.

// what: what the string measures; openings, meeting, measure, grids: the options the command takes
// for it; picks: the walls (or the one grid line) picked so far, each with where it was clicked;
// made: the last string the server took, whose note the palette shows until the picks change or the
// tool is put down.
const AD = { what: 'openings', openings: 'centres', meeting: 'faces', measure: 'faces', grids: false, picks: [], made: null };
C.autoDimensions = AD; // the browser test reads this

const WHAT = { openings: 'Openings along walls', walls: 'Walls side by side', grid: 'Grid lines' };
const OPENINGS = { centres: 'Centres', edges: 'Edges', none: 'None' };
const MEETING = { faces: 'Faces', centres: 'Centres', lines: 'Reference lines', none: 'None' };
const MEASURE = { faces: 'Faces', centres: 'Centres', lines: 'Reference lines' };

DTOOLS.architecture.push(['auto-dim', 'Auto Dimension', 'dim', 'Pick walls or a grid line, then click where the string goes.']);
TOOLNAME['auto-dim'] = 'auto dimension';
Object.assign(WORDS, { 'dimension.auto': 'made a string of dimensions' });
Object.assign(STEP_WORDS, { 'dimension.auto': 'making a string of dimensions' });

const grids = () => AD.what === 'grid';
/** Whether a string this tool asked for still waits on the server's answer (core/problems.js holds each edit a tool sends until it is answered). */
const asking = () => [...C.asked.values()].some((ask) => ask.where === 'auto-dim');

/** The picks go, and with them the note on the last string made: it is said of what was picked. */
function letGo() {
  AD.picks = [];
  AD.made = null;
}

/** A click in the plan with the tool in hand: a wall or a grid line is picked (again: let go), an empty place sends the string through it. */
function autoClick(at, event) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a dimension belongs to one view.');
    return;
  }
  const datum = event.target.closest?.('g.datum.own');
  const element = event.target.closest?.('g.element[data-id]');
  const wall = element ? hostWall(element.dataset.id) : null;
  const hit = grids() ? (datum?.dataset.kind === 'grid' ? { id: datum.dataset.datum, name: datum.dataset.name || datum.dataset.datum } : null) : wall ? { id: wall, name: C.elements.get(wall)?.el.name || wall } : null;
  if (hit) {
    const known = AD.picks.findIndex((pick) => pick.id === hit.id);
    if (known >= 0) AD.picks.splice(known, 1);
    else if (grids()) AD.picks = [{ ...hit, at: [at.x, at.y] }];
    else AD.picks.push({ ...hit, at: [at.x, at.y] });
    AD.made = null;
  } else if (datum || element) {
    // Anything else pressed picks nothing, so nothing is sent for it: the words say why.
    const id = element?.dataset.id;
    say(
      grids()
        ? 'Pick a grid line: the string runs across it and every straight grid line that runs with it.'
        : id
          ? `${C.elements.get(id)?.el.name || id} is not a wall, nor a door, window or opening in one: pick walls.`
          : 'Pick walls: the string measures them.',
    );
    return;
  } else if (asking()) {
    // The string asked for is not answered yet: this press (the second of a double click) is part
    // of the same action, so it asks for nothing more.
    return;
  } else if (!AD.picks.length) {
    say(grids() ? 'Pick a grid line first.' : 'Pick a wall first.');
    return;
  } else {
    const args = { dimension: newId('DIM'), view: C.openView, what: AD.what, through: typedPoint(snapped(at)) };
    if (grids()) args.grid = AD.picks[0].id;
    else Object.assign(args, { walls: AD.picks.map((pick) => pick.id), grids: AD.grids });
    if (AD.what === 'openings') Object.assign(args, { openings: AD.openings, meeting: AD.meeting });
    if (AD.what === 'walls') args.measure = AD.measure;
    // The picks stay until the server takes the step: a refusal leaves them, to change one and try again.
    manage('dimension.auto', args, 'auto-dim', () => {
      AD.picks = [];
      AD.made = args.dimension;
      $('#hint').innerHTML = hint();
      refreshSide();
      queueDraw();
    });
  }
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The wall a click on `id` picks: the element itself if it is a wall, or the wall a door, window or opening in it is hosted on; null for anything else (a column, a floor), which picks nothing. */
function hostWall(id) {
  const el = C.elements.get(id)?.el;
  if (!el) return null;
  if (el.kind === 'wall') return id;
  return (el.references || []).find((ref) => C.elements.get(ref.element)?.el.kind === 'wall')?.element ?? null;
}

/** What the tool has picked, numbered where each was clicked; the plan's drawing calls this. */
function picksSvg(s) {
  if (S.tool !== 'auto-dim') {
    if (AD.picks.length || AD.made) letGo();
    return '';
  }
  return AD.picks
    .map((pick, i) => {
      const [x, y] = pick.at;
      return `<g class="auto-dim-pick" data-pick="${i}" data-element="${esc(pick.id)}"><circle class="bub" cx="${n0(x)}" cy="${n0(y)}" r="${n0(110 * s)}"/>${TX(x, y + 45 * s, s, String(i + 1), 'tn', 150)}</g>`;
    })
    .join('');
}

function autoHint() {
  if (S.tool !== 'auto-dim') return undefined;
  if (!C.openView) return '<b>Auto Dimension:</b> open a plan view in the project browser first: a dimension belongs to one view.';
  const count = AD.picks.length;
  if (grids()) return count ? '<b>Auto Dimension:</b> click an empty place to put the string of grid lines there. Esc to stop.' : '<b>Auto Dimension:</b> pick a grid line. Esc to stop.';
  return count
    ? `<b>Auto Dimension:</b> ${count} picked. Pick another wall, or click an empty place to put the string there. Esc to stop.`
    : '<b>Auto Dimension:</b> pick walls. Esc to stop.';
}

/** A select of `choices` for the option `key`. */
function choose(key, choices, label) {
  const options = Object.entries(choices).map(([value, text]) => `<option value="${value}"${AD[key] === value ? ' selected' : ''}>${esc(text)}</option>`);
  return `<select class="inp" data-chg="autodimoption" data-a="${key}" data-key="auto-dim-${key}" aria-label="${esc(label)}">${options.join('')}</select>`;
}

/** The tool's options while it is in hand. */
function autoPalette() {
  if (S.tool !== 'auto-dim' || !canEdit()) return undefined;
  let html = typeSel('dim', 'Auto Dimension', '<b>New string of dimensions</b>');
  if (!C.openView) return `${html}<p class="pad small faint" data-auto-dim="no-view">Open a plan view in the project browser first: a dimension belongs to one view.</p>`;
  html += '<table class="props">';
  html += prow('Measure', choose('what', WHAT, 'What the string measures'));
  if (AD.what === 'openings') {
    html += prow('Openings', choose('openings', OPENINGS, 'Which places of doors, windows and openings'));
    html += prow('Walls that meet', choose('meeting', MEETING, 'Which lines of the walls that meet'));
  }
  if (AD.what === 'walls') html += prow('Of each wall', choose('measure', MEASURE, 'Which lines of each wall'));
  if (!grids()) {
    const ticked = AD.grids ? ' checked' : '';
    html += prow('Grid lines', `<label class="small"><input type="checkbox" data-chg="autodimgrids" data-key="auto-dim-grids"${ticked}> ${AD.what === 'openings' ? 'Those across the walls' : 'Those between the walls'}</label>`);
  }
  const picked = AD.picks.map((pick) => `<li>${esc(pick.name)}</li>`).join('');
  html += prow('Picked', picked ? `<ol class="pad" data-auto-dim-picks>${picked}</ol>` : 'Nothing yet');
  html += '</table>';
  if (AD.picks.length) html += '<div class="pad"><button class="btn sm" data-act="autodimclear">Clear the picks</button></div>';
  const how = grids()
    ? 'Pick a grid line, then click where the string goes: it measures that grid line and every straight one that runs with it.'
    : AD.what === 'walls'
      ? 'Pick walls that run one way, then click where the string goes, across them.'
      : 'Pick walls that run one way, then click where the string goes, along them.';
  // What the last string made left out, in the server's words (`@dimension.note`, FORMAT.md).
  const note = C.dimensions?.list?.find((d) => d.id === AD.made)?.note;
  const left = note ? `<p class="pad small" data-auto-dim-note>${esc(note)}</p>` : '';
  return `${html}<p class="pad small muted">${how}</p>${left}${problem('auto-dim')}`;
}

CHG.autodimoption = (select) => {
  const key = select.dataset.a;
  const was = AD.what;
  AD[key] = select.value;
  if (key === 'what' && grids() !== (was === 'grid')) letGo();
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
};
CHG.autodimgrids = (box) => {
  AD.grids = box.checked;
};
ACT.autodimclear = () => {
  letGo();
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
};
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || (!AD.picks.length && !AD.made)) return;
  event.preventDefault(); // this Esc ends the picking alone
  letGo();
  queueDraw();
  refreshSide();
});

/** The button in the Annotate tab's Dimension panel. */
function autoButton(config) {
  const panel = config.tabs?.find((tab) => tab.id === 'ann')?.panels.find((p) => p.label === 'Dimension');
  if (!panel || panel.items.some((item) => item.a === 'architecture:auto-dim')) return;
  panel.items.push(DT_('architecture', 'auto-dim'));
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'auto-dim', discipline: 'architecture', order: 342, place: (at, event) => autoClick(at, event), test: 'Auto dimensions' });
register.ribbons({ id: 'auto-dimension-tool', order: 73, ribbon: (config) => autoButton(config) });
register.hints({ id: 'auto-dimension', order: 21, hint: () => autoHint() });
register.palettes({ id: 'auto-dimension', order: 91, palette: () => autoPalette() });
register.layers({ id: 'auto-dimension', order: 41, over: (scale) => picksSvg(scale) });
register.models({ id: 'auto-dimension', order: 71, forget: () => letGo() });

export { AD };
