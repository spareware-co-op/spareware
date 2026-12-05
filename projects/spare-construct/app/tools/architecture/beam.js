// Tool: the beam tool, structural beams in the plan and the properties palette.

import { register } from '../../core/registry.js';
import { C, levelOf, ofOpen, openKey, readInBackground, say } from '../../core/state.js';
import { around, outlineOf, steps } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { parametersTable, paramsFor, refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw, snap, toModel } from '../../core/plan.js';
import { levelName, modelLevels } from '../project/levels.js';
import { READ_ONLY, readOnlyTable } from './floor.js';

// --- The beam tool, and a beam in the plan and the properties palette ---
// A beam is made by its type (chosen in the properties palette from the server's list: its section,
// a rectangle or a profile, and its material are the type's) between two points or along a grid
// line. Its top runs along its line: the start's top is the plan's level plus an offset, and the end
// stands `rise` above the start. Two clicks place one beam (`beam.place`): an end clicked by a grid
// intersection is held on its two grid lines, so it follows them when they move. A click on a grid
// line places a beam between each pair of its neighbouring intersections, all one `beam.place.grids`
// edit, so a line of beams is one step to undo (crates/construct-beams' FORMAT.md). The page works
// out no geometry beyond which intersection is nearest a click and the order of the intersections
// along the clicked line: the intersections, the plan cut planes, every beam's height above zero and
// its cut-backs at the columns and beams it frames into come from the server (`/beams`), the
// quantities from the beam's read-only parameters, and a refusal is the server's words, under the
// tool's options or the beam's. A beam whose grid line is deleted keeps that end's place as a point
// and is noticed in the properties palette. In the plan a beam is the outline of the shape the
// server built: thin where it is all below the view's cut plane, dashed where it is all above it (as
// beams over a floor plan are), filled where the plane cuts it. In 3D it is the shape the browser
// built, as any shape.

const isBeam = (record) => record?.kind === 'beam' && record?.recipe?.op === 'beam';
const MODES = [
  ['points', 'Between two points'],
  ['line', 'Along a grid line'],
];
// How near a grid intersection, in millimetres, a click holds an end on its grid lines.
const NEAR_MM = 300;

DTOOLS.architecture.push(['beam', 'Beam', 'family', 'Click where the beam starts and where it ends, or click a grid line.']);
TOOLNAME.beam = 'beam';
Object.assign(WORDS, {
  'beam.place': 'placed a beam',
  'beam.place.grids': 'placed beams along a grid line',
  'beam.type': 'changed the type of',
  'beam.levels': 'changed the level or rise of',
  'beam.move': 'moved',
  'beam.delete': 'deleted',
  'beam.defaults': 'made the default beam types',
});
Object.assign(STEP_WORDS, {
  'beam.place': 'placing a beam',
  'beam.place.grids': 'placing beams along a grid line',
  'beam.type': 'a beam’s type',
  'beam.levels': 'a beam’s level or rise',
  'beam.move': 'moving a beam',
  'beam.delete': 'deleting a beam',
  'beam.defaults': 'making the default beam types',
});

// type: a beam type's ID (null: the first); from: the first click of two, as an end; to: where the pointer is
C.beamTool = { type: null, mode: 'points', offset: '0', rise: '0', from: null, to: null };
C.beamsView = null; // { key, view } of the open model, as the server reads it
C.beamsEpoch = 0; // goes up when an entry may change what `/beams` says

/** The open model's beam types, beams, grid crossings, plan cuts and profiles as the server reads them; null until they have come. */
function beamsView() {
  if (!C.model) return null;
  const key = `${openKey()}/${C.paramsEpoch}/${C.beamsEpoch}`;
  if (C.beamsView?.key !== key && C.beamsLoading !== key) {
    readInBackground('beams', 'beamsLoading', key, (view) => {
      C.beamsView = { key, view };
      refreshSide();
      queueDraw();
    });
  }
  return ofOpen(C.beamsView?.key) ? C.beamsView.view : null;
}

/** An entry arrived for the open model: what a beam's ends, cut-backs, type or height may now be. */
function beamsChanged(entry) {
  if (/^(beam|column|level|grid|view|type|parameter|profile)\.|^edit\.(undo|redo)$/.test(entry.cmd)) C.beamsEpoch += 1;
}

/** The server's row for a beam, once the view has come. */
const beamInfo = (id) => beamsView()?.beams.find((b) => b.id === id);

/** The type a new beam has: the tool's choice if the server lists it, else the first listed. */
function beamType(view) {
  return view?.types.some((t) => t.id === C.beamTool.type) ? C.beamTool.type : view?.types[0]?.id ?? null;
}

function beamToolHtml() {
  let html = typeSel('family', 'Beam', '<b>New beam</b>');
  const view = beamsView();
  if (!view) return `${html}<p class="pad small faint">Loading the beam types.</p>`;
  if (!view.types.length) {
    return `${html}<p class="pad small muted">This model has no beam types yet.</p><div class="pad"><button class="btn sm" data-act="stackbeamdefaults" data-key="beam-defaults">Add the default beam types</button></div>${problem('beam-draw')}`;
  }
  const tool = C.beamTool;
  const type = beamType(view);
  const here = levelOf();
  const base = (modelLevels() || []).find((level) => level.id === here)?.name ?? here;
  const types = view.types.map((t) => `<option value="${esc(t.id)}"${t.id === type ? ' selected' : ''}>${esc(t.name)}</option>`);
  const modes = MODES.map(([id, label]) => `<option value="${id}"${id === tool.mode ? ' selected' : ''}>${label}</option>`);
  const field = (key, label, value) => `<input class="inp" data-chg="beamtool${key}" data-key="beam-${key}" value="${esc(value)}" aria-label="${esc(label)}">`;
  html += '<table class="props">';
  html += prow('Type', `<select class="inp" data-chg="beamtooltype" data-key="beam-type" aria-label="Type of the beam">${types.join('')}</select>`);
  html += prow('Place', `<select class="inp" data-chg="beamtoolmode" data-key="beam-mode" aria-label="How the beam is placed">${modes.join('')}</select>`);
  html += prow('Level', esc(base));
  html += prow('Offset', field('offset', 'Offset of the beam’s top from its level', tool.offset));
  html += prow('Rise', field('rise', 'How far the end stands above the start', tool.rise));
  html += '</table>';
  html += tool.mode === 'line'
    ? '<p class="pad small muted">Click a grid line: a beam goes between each pair of its neighbouring intersections.</p>'
    : `<p class="pad small muted" data-beam-from>${tool.from ? 'Click where the beam ends.' : 'Click where the beam starts. An end by a grid intersection stays on its grid lines.'}</p>`;
  return html + problem('beam-draw');
}

CHG.beamtooltype = (select) => {
  C.beamTool.type = select.value;
};
CHG.beamtoolmode = (select) => {
  Object.assign(C.beamTool, { mode: select.value, from: null, to: null });
  refreshSide();
  queueDraw();
  $('#hint').innerHTML = hint();
};
CHG.beamtooloffset = (input) => {
  C.beamTool.offset = input.value;
  input.blur();
};
CHG.beamtoolrise = (input) => {
  C.beamTool.rise = input.value;
  input.blur();
};
ACT.stackbeamdefaults = () => manage('beam.defaults', {}, 'beam-draw');

function beamHint() {
  if (C.beamTool.mode === 'line') return '<b>Beam:</b> click a grid line to put a beam between each pair of its intersections. Esc to stop.';
  if (C.beamTool.from) return '<b>Beam:</b> click where it ends. Esc lets the start go.';
  return '<b>Beam:</b> click where it starts. Choose its type, offset and rise in the properties palette.';
}

/** The ribbon: the beam tool beside the column tool, in the Build panel. */
function beamRibbon(config) {
  const build = config.tabs?.find((tab) => tab.id === 'arch')?.panels.find((panel) => panel.label === 'Build');
  if (!build || build.items.some((item) => item.a === 'architecture:beam')) return;
  const after = build.items.findIndex((item) => item.a === 'architecture:column');
  const roof = build.items.findIndex((item) => item.a === 'architecture:roof');
  build.items.splice((after >= 0 ? after : roof) + 1, 0, DT_('architecture', 'beam'));
}

/** The number the next beam's name is given: B1, B2, ... after the highest the model has. */
function nameFrom(view) {
  const used = (view?.beams ?? []).map((b) => /^B(\d+)$/.exec(b.name)).filter(Boolean).map((m) => Number(m[1]));
  return Math.max(0, ...used) + 1;
}

/** What every new beam shares, as `beam.place` and `beam.place.grids` take it; null (with the absence said) without a type. */
function sharedArgs(view) {
  const type = beamType(view);
  if (!type) {
    say('This model has no beam types yet.');
    return null;
  }
  return { type, level: levelOf(), offset: C.beamTool.offset, rise: C.beamTool.rise };
}

/** A crossing's point in millimetres (the server's typed text). */
const crossingMm = (c) => [parseFloat(c.x), parseFloat(c.y)];

/** An end where a click is: on the grid intersection nearest it, if one is near enough, else the snapped point. */
function endAt(view, at) {
  let best = null;
  for (const c of view?.crossings ?? []) {
    const [x, y] = crossingMm(c);
    const away = Math.hypot(x - at.x, y - at.y);
    if (away <= NEAR_MM && (!best || away < best.away)) best = { away, c, x, y };
  }
  if (best) return { mm: [best.x, best.y], sent: { first: best.c.first, second: best.c.second, cross: best.c.cross } };
  const mm = [snap(at.x), snap(at.y)];
  return { mm, sent: mm.map((v) => `${v} mm`) };
}

/** A click in the plan, between two points: the first holds the start, the second places the beam. */
function placeBeam(at) {
  if (C.beamTool.mode !== 'points') return;
  const view = beamsView();
  const end = endAt(view, at);
  const tool = C.beamTool;
  if (!tool.from) {
    tool.from = end;
    tool.to = end.mm;
    refreshSide();
    queueDraw();
    $('#hint').innerHTML = hint();
    return;
  }
  const shared = sharedArgs(view);
  if (!shared) return;
  manage('beam.place', { element: newId('B'), name: `B${nameFrom(view)}`, ...shared, start: tool.from.sent, end: end.sent }, 'beam-draw');
  Object.assign(tool, { from: null, to: null });
  refreshSide();
  queueDraw();
  $('#hint').innerHTML = hint();
}

/** The outline of a grid line as the page drew it: two points for a straight one. */
const gridOutline = (id) => C.datums.get(C.model?.id)?.get(id)?.shape?.displays?.[0]?.outline ?? null;
const gridName = (id) => C.datums.get(C.model?.id)?.get(id)?.el.name ?? id;

/** The crossings on a grid line, in their order along it (from the end it was drawn from). */
function alongLine(view, id) {
  const outline = gridOutline(id);
  const on = (view?.crossings ?? []).filter((c) => c.first === id || c.second === id);
  if (!outline || outline.length < 2) return on;
  const [[x0, y0], [x1, y1]] = outline;
  const along = (c) => {
    const [x, y] = crossingMm(c);
    return (x - x0) * (x1 - x0) + (y - y0) * (y1 - y0);
  };
  return on.sort((a, b) => along(a) - along(b));
}

/** One `beam.place.grids` for a beam between each pair of neighbouring crossings on a grid line. */
function placeAlong(id) {
  const view = beamsView();
  const crossings = alongLine(view, id);
  if (crossings.length < 2) {
    say(`Grid ${gridName(id)} crosses fewer than two grid lines, so it has no bay for a beam.`);
    return;
  }
  const shared = sharedArgs(view);
  if (!shared) return;
  const first = nameFrom(view);
  const grid = (c) => ({ first: c.first, second: c.second, cross: c.cross });
  const beams = crossings.slice(1).map((c, i) => ({ element: newId('B'), name: `B${first + i}`, start: grid(crossings[i]), end: grid(c) }));
  manage('beam.place.grids', { ...shared, beams }, 'beam-draw');
}

// In the plan, before the elements' own handlers: the beam tool's pick of a grid line.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'beam' || C.beamTool.mode !== 'line') return;
    if (!event.target.closest?.('#pv-canvas svg')) return;
    event.stopPropagation();
    if (!canEdit()) {
      say('Open a model in your team’s WIP to add to it.');
      return;
    }
    const line = event.target.closest('g.datum.own');
    if (line) placeAlong(line.dataset.datum);
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (S.tool !== 'beam' || !C.beamTool.from || !$('#pv-canvas svg')) return;
  const at = toModel(event);
  C.beamTool.to = endAt(beamsView(), at).mm;
  queueDraw();
});
document.addEventListener('keydown', (event) => {
  if (S.tool !== 'beam' || event.key !== 'Escape') return;
  Object.assign(C.beamTool, { from: null, to: null });
  refreshSide();
  queueDraw();
});

/** What the tool sketches over the plan: the line from the start to the pointer. */
function beamSketch() {
  const { from, to } = C.beamTool;
  if (S.tool !== 'beam' || !C.model || !from || !to) return '';
  return `<g class="beam-sketch">${PL([from.mm, to], 'beam-rubber')}</g>`;
}

/** How the open plan sees a beam: `cut` where its cut plane crosses it, `below` where it is all under it, `above` where it is all over it. */
function cutState(piece, info) {
  const view = beamsView();
  if (!view || !info?.top || !piece.shape) return 'cut';
  const plan = view.plans.find((p) => p.view === C.openView) ?? view.plans.find((p) => p.level === levelOf());
  if (!plan) return 'cut';
  // The shape is built about the start's top, so its heights above zero are the top's plus its own.
  const top = steps(info.top.value) / 6400;
  const { min, max } = piece.shape.bounds;
  const cut = steps(plan.cut.value) / 6400;
  if (top + max[2] <= cut) return 'below';
  if (top + min[2] > cut) return 'above';
  return 'cut';
}

/** A beam in the plan: the outline of its shape, as the plan's cut plane sees it. */
function beamInPlan(piece, data, scale) {
  const { el: e } = piece;
  const box = around(piece);
  const chosen = S.sel === e.id;
  const state = cutState(piece, beamInfo(e.id));
  let group = chosen ? RC(box.x - 100, box.y - 100, box.w + 200, box.d + 200, 'halo') : '';
  group += outlineOf(piece, `body beam beam-${state}${chosen ? ' sel' : ''}`);
  const claim = heldClaim(e.id);
  if (claim) {
    const theirs = claim.person !== C.me.person.id;
    group += RC(box.x - 120, box.y - 120, box.w + 240, box.d + 240, `claim ${theirs ? 'theirs' : 'mine'}`);
    if (theirs) group += TX(box.x + box.w / 2, box.y - 300, scale, `${claim.name} editing`, 'claimt', 260);
  }
  return `<g ${data}>${group}</g>`;
}

/** Where an end is, in words: the grid lines it is held on, or its point. */
function endWords(at) {
  if (at.on === 'grids') return `${esc(gridName(at.first))} and ${esc(gridName(at.second))}`;
  return `<span class="mono">${esc(at.x)}, ${esc(at.y)}</span>`;
}

/** What the properties palette shows of a selected beam. */
function beamProperties(piece) {
  const { el: e, shape, failed } = piece;
  const view = paramsFor(piece);
  const beams = beamsView();
  const info = beams?.beams.find((b) => b.id === e.id);
  const claim = heldClaim(e.id);
  const editable = canEdit();
  let html = typeSel('family', 'Beam', `<b>${esc(e.name)}</b>`);
  html += '<table class="props" data-beam-element>';
  if (view) html += prow('Category', esc(view.category?.name || 'None'));
  if (info && beams) {
    if (editable) {
      const types = beams.types.map((t) => `<option value="${esc(t.id)}"${t.id === info.type ? ' selected' : ''}>${esc(t.name)}</option>`);
      const levels = (modelLevels() || []).map((level) => `<option value="${esc(level.id)}"${level.id === info.base?.level ? ' selected' : ''}>${esc(level.name)}</option>`);
      html += prow('Type', `<select class="inp" data-chg="beamtype" data-key="beam-own-type" aria-label="Type of the beam">${types.join('')}</select>`);
      html += prow('Level', `<select class="inp" data-chg="beamlevel" data-key="beam-own-level" aria-label="Level of the beam">${levels.join('')}</select>`);
      html += prow('Offset', `<input class="inp" data-chg="beamoffset" data-key="beam-own-offset" value="${esc(info.base?.offset ?? '0 mm')}" aria-label="Offset of the beam’s top from its level">`);
      html += prow('Rise', `<input class="inp" data-chg="beamrise" data-key="beam-own-rise" value="${esc(info.rise)}" aria-label="How far the end stands above the start">`);
    } else {
      html += prow('Type', esc(beams.types.find((t) => t.id === info.type)?.name ?? 'None'));
      html += prow('Level', esc(levelName(e)));
      html += prow('Rise', esc(info.rise));
    }
    html += prow('Starts at', `<span data-beam-end="start">${endWords(info.start)}</span>`);
    html += prow('Ends at', `<span data-beam-end="end">${endWords(info.end)}</span>`);
  }
  if (!shape) html += prow('Shape', esc(info?.words || failed?.message || 'Not built yet'));
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (info?.released) {
    html += `<div class="note small" data-beam-released>An end stood on ${esc(info.released)}, which was deleted. It keeps its place as a point.</div>`;
  }
  html += problem('beam-edit');
  if (view?.parameters.some((p) => p.from !== READ_ONLY)) html += parametersTable(view);
  if (view) {
    html += readOnlyTable(view);
    html += '<div class="pad"><button class="btn sm" data-act="stacktypes">Types…</button> <button class="btn sm" data-act="stackparams">Project parameters…</button></div>';
  }
  if (editable) html += '<div class="pad"><button class="btn sm" data-act="stackdelete" data-key="beam-delete">Delete beam</button></div>';
  return html;
}

const selectedBeam = () => (isBeam(C.elements.get(S.sel)?.el) ? S.sel : null);
CHG.beamtype = (select) => {
  if (selectedBeam()) manage('beam.type', { elements: [S.sel], type: select.value }, 'beam-edit');
};
CHG.beamlevel = (select) => {
  if (selectedBeam()) manage('beam.levels', { elements: [S.sel], level: select.value }, 'beam-edit');
};
CHG.beamoffset = (input) => {
  if (selectedBeam()) manage('beam.levels', { elements: [S.sel], offset: input.value }, 'beam-edit');
  input.blur();
};
CHG.beamrise = (input) => {
  if (selectedBeam()) manage('beam.levels', { elements: [S.sel], rise: input.value }, 'beam-edit');
  input.blur();
};

/** The properties palette's beam part: the tool's options, or a selected beam; '' for anything else. */
function beamPalette(piece) {
  if (S.tool === 'beam' && canEdit()) return beamToolHtml();
  if (piece && isBeam(piece.el) && !(S.tool === 'wall' && canEdit())) return beamProperties(piece);
  return '';
}

const deleteBeforeBeams = ACT.stackdelete;
ACT.stackdelete = () => {
  const piece = C.elements.get(S.sel);
  if (!piece || !isBeam(piece.el)) {
    deleteBeforeBeams();
    return;
  }
  if (!canEdit()) return;
  manage('beam.delete', { elements: [S.sel] }, 'beam-edit');
  S.sel = null;
  refresh();
};

const toolBeforeBeams = ACT.tool;
ACT.tool = (button) => {
  Object.assign(C.beamTool, { from: null, to: null });
  toolBeforeBeams(button);
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'beam', discipline: 'architecture', order: 145, place: (at) => placeBeam(at) });
register.ribbons({ id: 'beam', order: 75, ribbon: (config) => beamRibbon(config) });
register.hints({ id: 'beam', order: 115, hint: () => (S.tool === 'beam' ? beamHint() : undefined) });
register.palettes({ id: 'beam', order: 85, palette: (piece) => beamPalette(piece) || undefined });
register.elements({ id: 'beam', order: 95, owns: isBeam, inPlan: (piece, data, scale) => beamInPlan(piece, data, scale), pickOnly: true });
register.layers({ id: 'beam-sketch', order: 75, over: () => beamSketch() });
register.logs({ id: 'beams', order: 55, entry: (entry) => beamsChanged(entry) });
