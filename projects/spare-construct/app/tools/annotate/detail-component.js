// Tool: Detail Component.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedLength } from '../architecture/grid.js';
import { DL, annotateButton, band, pointOf, registerKind, registerSketch, typedPoint } from './detail.js';

// --- Detail Component ---
// A detail component is a 2D drawing from the library of detail components (lines and fills of
// its own design: a timber section, blocking, insulation) placed in one view at a point, turned by
// any angle (`detail.component.create`), or repeated along a line at a spacing (`detail.repeat.create`:
// the server works out how many copies the line holds and where each stands). The listing names
// the library's components (`GET .../views/<view>/detail`, `library`), and the server draws every
// copy over that view's model, in that view only. A picked one has its place, turn and spacing
// changed in the properties palette (`detail.component.move`, `detail.repeat.line`,
// `detail.repeat.spacing`); Delete removes it. The page checks nothing: a spacing of nothing, a
// component that is not in the library and the rest are the server's refusals, in its words.

// recipe: the library component new ones are; repeating: along a line, not at a point;
// rotation, spacing: typed; picks: the points clicked so far (for a line).
const CP = { recipe: null, repeating: false, rotation: '0°', spacing: '600 mm', picks: [] };
C.detailComponent = CP; // the browser test reads this

DTOOLS.architecture.push(['detail-component', 'Detail Component', 'family', 'Choose a component in the properties palette, then click in the view to place it.']);
TOOLNAME['detail-component'] = 'detail component';
Object.assign(WORDS, {
  'detail.component.create': 'placed a detail component',
  'detail.component.move': 'moved a detail component',
  'detail.component.delete': 'deleted a detail component',
  'detail.repeat.create': 'repeated a detail component along a line',
  'detail.repeat.line': 'moved the line of a repeating detail component',
  'detail.repeat.spacing': 'changed the spacing of a repeating detail component',
  'detail.repeat.delete': 'deleted a repeating detail component',
});
Object.assign(STEP_WORDS, {
  'detail.component.create': 'placing a detail component',
  'detail.component.move': 'moving a detail component',
  'detail.component.delete': 'deleting a detail component',
  'detail.repeat.create': 'repeating a detail component',
  'detail.repeat.line': 'moving a repeating detail component',
  'detail.repeat.spacing': 'changing the spacing of a repeating detail component',
  'detail.repeat.delete': 'deleting a repeating detail component',
});

const sketching = () => S.tool === 'detail-component' && CP.picks.length > 0;
/** The library's components for the open view; null until the listing has come. */
const library = () => DL.listing?.library ?? null;
/** The component new ones are: the chosen one if the library has it, else the first. */
const chosen = () => {
  const all = library() ?? [];
  return all.find((r) => r.key === CP.recipe)?.key ?? all[0]?.key ?? null;
};

/** A stored angle (`angle:<units>`, 9 000 000 to a degree) as typed degrees. */
function angleText(stored) {
  const degrees = Number(String(stored).split(':').pop()) / 9000000;
  return `${String(Number(degrees.toFixed(7)))}°`;
}

function componentHint() {
  if (!C.openView) return '<b>Detail component:</b> open a plan view in the project browser first: a detail component belongs to one view.';
  if (CP.repeating) return `<b>Detail component:</b> pick ${CP.picks.length ? 'the end of the line it repeats along' : 'the start of the line it repeats along'}. Esc to stop.`;
  return '<b>Detail component:</b> click where its origin goes. Esc to stop.';
}

/** A click in the plan with the tool: the component placed there, or the next end of its line. */
function placeComponent(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a detail component belongs to one view.');
    return;
  }
  const recipe = chosen();
  if (!recipe) {
    say('The library has no detail components yet.');
    return;
  }
  const point = snapped(at, CP.repeating ? { from: CP.picks.at(-1) } : {});
  if (CP.repeating) {
    CP.picks.push(point);
    if (CP.picks.length === 2) {
      const [from, to] = CP.picks;
      CP.picks = [];
      manage('detail.repeat.create', { repeat: newId('DR'), view: C.openView, recipe, from: typedPoint(from), to: typedPoint(to), spacing: CP.spacing, rotation: CP.rotation }, 'detail-component');
    }
  } else {
    manage('detail.component.create', { component: newId('DC'), view: C.openView, recipe, position: typedPoint(point), rotation: CP.rotation }, 'detail-component');
  }
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The line being picked, to the pointer. */
function componentSketch(s) {
  if (S.tool !== 'detail-component') {
    CP.picks = [];
    return '';
  }
  if (!CP.picks.length) return '';
  const [x, y] = CP.picks[0];
  const line = DL.hover ? PL([CP.picks[0], DL.hover], 'ln fn dsh detail-sketch') : '';
  return `${line}<circle class="apf detail-sketch" data-detail-pick="0" cx="${n0(x)}" cy="${n0(y)}" r="${n0(60 * s)}"/>`;
}
registerSketch(sketching, () => (CP.repeating ? CP.picks.at(-1) ?? null : null));

document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || !sketching()) return;
  event.preventDefault(); // this Esc ends the placing alone
  CP.picks = [];
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
});

/** A select of the library's components, `current` chosen. */
function recipeSelect(key, change, current) {
  const options = (library() ?? []).map((r) => `<option value="${esc(r.key)}"${r.key === current ? ' selected' : ''}>${esc(r.name)}</option>`).join('');
  return `<select class="inp" data-chg="${change}" data-key="${key}" aria-label="Detail component">${options}</select>`;
}

/** The options while the tool is in hand. */
function componentToolHtml() {
  let html = typeSel('family', 'Detail component', '<b>New detail component</b>');
  if (!C.openView) return `${html}<p class="pad small faint" data-detail-tool="no-view">Open a plan view in the project browser first: a detail component belongs to one view.</p>`;
  if (!library()) return `${html}<p class="pad small faint">Loading the library.</p>`;
  html += '<table class="props">';
  html += prow('Component', recipeSelect('detail-component-recipe', 'stackdtlrecipe', chosen()));
  html += prow('Rotation', `<input class="inp" size="8" data-chg="stackdtltoolturn" data-key="detail-component-rotation" value="${esc(CP.rotation)}" aria-label="Rotation of new detail components">`);
  html += prow('Repeat', `<label class="small"><input type="checkbox" data-chg="stackdtlrepeat" data-key="detail-component-repeat"${CP.repeating ? ' checked' : ''}> Along a line</label>`);
  if (CP.repeating) html += prow('Spacing', `<input class="inp" size="8" data-chg="stackdtltoolspacing" data-key="detail-component-spacing" value="${esc(CP.spacing)}" aria-label="Spacing of the copies">`);
  html += '</table>';
  html += `<p class="pad small muted">${CP.repeating ? 'Click the start of the line, then its end: a copy stands at the start and one every spacing along it.' : 'Click where its origin goes; it is turned by the rotation.'}</p>`;
  return html + problem('detail-component');
}

CHG.stackdtlrecipe = (select) => {
  CP.recipe = select.value;
  refreshSide();
};
CHG.stackdtltoolturn = (input) => {
  CP.rotation = input.value;
  refreshSide();
};
CHG.stackdtltoolspacing = (input) => {
  CP.spacing = input.value;
  refreshSide();
};
CHG.stackdtlrepeat = (box) => {
  CP.repeating = box.checked;
  CP.picks = [];
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
};

const pointInputs = (key, p, label) => {
  const input = (axis) => `<input class="inp" size="9" data-chg="stackdtlplace" data-key="${key}:${axis}" value="${esc(typedLength(p[axis]))}" aria-label="${label} ${axis}"${canEdit() ? '' : ' disabled'}>`;
  return `x ${input('x')} y ${input('y')}`;
};
const typedAt = (key) => ({ x: $(`#pv-side input[data-key="${key}:x"]`).value, y: $(`#pv-side input[data-key="${key}:y"]`).value });
const turnInput = (key, stored) => `<input class="inp" size="8" data-chg="stackdtlplace" data-key="${key}" value="${esc(angleText(stored))}" aria-label="Rotation"${canEdit() ? '' : ' disabled'}>`;

/** A picked component: where it stands and how it is turned. */
function componentProperties(item) {
  const claim = heldClaim(item.id);
  let html = typeSel('family', 'Detail component', `<b>${esc(item.recipe_name)}</b>`);
  html += `<table class="props" data-detail-component="${esc(item.id)}">${prow('Component', esc(item.recipe_name))}`;
  html += prow('Origin', pointInputs('detail-component-at', item.position, 'Origin'));
  html += prow('Rotation', turnInput('detail-component-turn', item.rotation));
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it. Move, copy and rotate work on it as on any element.</p>';
  return html + problem(`detail:${item.id}`);
}

/** A picked repeating component: its line, its spacing and how many copies the server worked out. */
function repeatProperties(item) {
  const claim = heldClaim(item.id);
  let html = typeSel('family', 'Repeating detail component', `<b>${esc(item.recipe_name)}</b>`);
  html += `<table class="props" data-detail-repeat="${esc(item.id)}">${prow('Component', esc(item.recipe_name))}`;
  html += prow('From', pointInputs('detail-repeat-from', item.from, 'Start'));
  html += prow('To', pointInputs('detail-repeat-to', item.to, 'End'));
  html += prow('Spacing', `<input class="inp" size="8" data-chg="stackdtlrepeatspacing" data-key="detail-repeat-spacing" value="${esc(typedLength(item.spacing))}" aria-label="Spacing"${canEdit() ? '' : ' disabled'}>`);
  html += prow('Rotation', turnInput('detail-repeat-turn', item.rotation));
  html += `${prow('Copies', `<span data-detail-count>${item.count}</span>`)}${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it. Move, copy and rotate work on it as on any element.</p>';
  return html + problem(`detail:${item.id}`);
}

CHG.stackdtlplace = (input) => {
  if (!canEdit() || !S.sel) return;
  const found = DL.listing;
  if (!found) return;
  const key = input.dataset.key;
  const where = `detail:${S.sel}`;
  if (key.startsWith('detail-component')) {
    manage('detail.component.move', { component: S.sel, position: typedAt('detail-component-at'), rotation: $('#pv-side input[data-key="detail-component-turn"]').value }, where);
  } else if (key.startsWith('detail-repeat-from') || key.startsWith('detail-repeat-to')) {
    manage('detail.repeat.line', { repeat: S.sel, from: typedAt('detail-repeat-from'), to: typedAt('detail-repeat-to') }, where);
  } else {
    CHG.stackdtlrepeatspacing();
  }
};
CHG.stackdtlrepeatspacing = () => {
  if (!canEdit() || !S.sel) return;
  const spacing = $('#pv-side input[data-key="detail-repeat-spacing"]').value;
  const rotation = $('#pv-side input[data-key="detail-repeat-turn"]').value;
  manage('detail.repeat.spacing', { repeat: S.sel, spacing, rotation }, `detail:${S.sel}`);
};

/** A placed component: a small band at its origin, to be picked by, and its halo. */
function componentDraw(item, s, picked) {
  const [x, y] = pointOf(item.position);
  const r = 200 * s;
  return band(s, picked, (look) => `<circle ${look} cx="${n0(x)}" cy="${n0(y)}" r="${n0(r)}"/>`);
}

/** A repeating component: a band along its line, and its halo. */
function repeatDraw(item, s, picked) {
  const [from, to] = [pointOf(item.from), pointOf(item.to)];
  return band(s, picked, (look) => `<line ${look} x1="${n0(from[0])}" y1="${n0(from[1])}" x2="${n0(to[0])}" y2="${n0(to[1])}"/>`);
}

registerKind({
  type: 'component',
  label: 'Detail component',
  items: (listing) => listing.components,
  draw: componentDraw,
  anchor: (item) => pointOf(item.position),
  properties: componentProperties,
  remove: { cmd: 'detail.component.delete', key: 'component' },
});
registerKind({
  type: 'repeat',
  label: 'Repeating component',
  items: (listing) => listing.repeats,
  draw: repeatDraw,
  anchor: (item) => pointOf(item.from),
  properties: repeatProperties,
  remove: { cmd: 'detail.repeat.delete', key: 'repeat' },
});

/** The ribbon: the tool in the Annotate tab's Detail panel. */
const componentRibbon = (config) => annotateButton(config, 'detail-component');

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'detail-component', discipline: 'architecture', order: 320, place: (at) => placeComponent(at) });
register.ribbons({ id: 'detail-component', order: 72, ribbon: componentRibbon });
register.hints({ id: 'detail-component', order: 130, hint: () => (S.tool === 'detail-component' ? componentHint() : undefined) });
register.palettes({ id: 'detail-component', order: 120, palette: () => (S.tool === 'detail-component' && canEdit() ? componentToolHtml() : undefined) });
register.layers({ id: 'detail-component-sketch', order: 73, over: (scale) => componentSketch(scale) });
