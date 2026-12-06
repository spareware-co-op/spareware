// Tool: Spot Slope.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw } from '../../core/plan.js';
import { pointerAt } from '../../core/snaps.js';
import { typedLength } from '../architecture/grid.js';
import { annotateButton, band, pointOf, registerKind, typedPoint } from './detail.js';

// --- Spot Slope ---
// A spot slope reads the slope of a floor or a roof at a point in a plan view: pick the sloped
// floor or roof, and the point on it is where the mark goes (`detail.slope.create`). Its value is
// never stored: the server works it out each time the view is asked for, exactly, from the face as
// the log's head has it, so it follows the floor or roof when that changes. The server draws the
// arrow along the way water runs; this page writes the server's words beside it (the slope in
// degrees and as rise over run), and where there is no slope to read (the face was deleted, made
// flat, or no longer under the point) the server's warning, by name. A picked one can be moved by
// typing its point (`detail.slope.move`); Delete removes it. The page works out nothing: a face
// that has no slope there refuses the mark, in the server's words, under the options.

DTOOLS.architecture.push(['detail-slope', 'Spot Slope', 'spot', 'Click a sloped floor or roof where the slope is wanted.']);
TOOLNAME['detail-slope'] = 'spot slope';
Object.assign(WORDS, {
  'detail.slope.create': 'marked a spot slope',
  'detail.slope.move': 'moved a spot slope',
  'detail.slope.delete': 'deleted a spot slope',
});
Object.assign(STEP_WORDS, {
  'detail.slope.create': 'marking a spot slope',
  'detail.slope.move': 'moving a spot slope',
  'detail.slope.delete': 'deleting a spot slope',
});

const SLOPING = ['floor', 'roof'];

function slopeHint() {
  if (!C.openView) return '<b>Spot slope:</b> open a plan view in the project browser first: a spot slope belongs to one plan.';
  return '<b>Spot slope:</b> click a sloped floor or roof where you want its slope read. Esc to stop.';
}

/** The floor or roof under a click, by the element drawn there, or null. */
function faceAt(event) {
  const group = event.target.closest?.('g.element[data-id]');
  const piece = group && C.elements.get(group.dataset.id);
  return piece && SLOPING.includes(piece.el.kind) ? piece.el.id : null;
}

/** A click in the plan with the tool: the mark, on the floor or roof clicked. */
function placeSlope(at, event) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a spot slope belongs to one plan.');
    return;
  }
  const face = faceAt(event);
  if (!face) {
    say('Click a floor or a roof: a spot slope reads the slope of one.');
    return;
  }
  const point = typedPoint(pointerAt(at));
  manage('detail.slope.create', { slope: newId('SS'), view: C.openView, face, at: point }, 'detail-slope');
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The options while the tool is in hand. */
function slopeToolHtml() {
  let html = typeSel('spot', 'Spot slope', '<b>New spot slope</b>');
  if (!C.openView) return `${html}<p class="pad small faint" data-detail-tool="no-view">Open a plan view in the project browser first: a spot slope belongs to one plan.</p>`;
  html += '<p class="pad small muted">Click a sloped floor or roof where its slope is wanted. The slope is worked out by the server each time, from the floor or roof as it is now, and is stored nowhere.</p>';
  return html + problem('detail-slope');
}

/** What a picked spot slope says: the slope in the server's words, or why there is none. */
function slopeProperties(item) {
  const claim = heldClaim(item.id);
  let html = typeSel('spot', 'Spot slope', `<b>${esc(item.id)}</b>`);
  html += `<table class="props" data-detail-slope="${esc(item.id)}">${prow('Reads', esc(item.face))}`;
  const input = (axis) => `<input class="inp" size="9" data-chg="stackdtlslopeat" data-key="detail-slope-at:${axis}" value="${esc(typedLength(item.at[axis]))}" aria-label="Point ${axis}"${canEdit() ? '' : ' disabled'}>`;
  html += prow('Point', `x ${input('x')} y ${input('y')}`);
  if (item.reading) {
    html += prow('Slope', `<span data-detail-slope-text>${esc(item.reading.text)}</span>`);
    if (item.reading.rise_over_run) html += prow('Rise over run', `<span data-detail-slope-ratio>${esc(item.reading.rise_over_run)}</span>`);
  } else {
    const why = item.warnings.map((w) => `<li class="note bad small" data-warning="${esc(w.kind)}">${esc(w.words)}</li>`).join('');
    html += prow('Slope', `<ul class="pad" data-detail-slope-warnings>${why}</ul>`);
  }
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it. Move and copy work on it as on any element.</p>';
  return html + problem(`detail:${item.id}`);
}

CHG.stackdtlslopeat = () => {
  if (!canEdit() || !S.sel) return;
  const at = { x: $('#pv-side input[data-key="detail-slope-at:x"]').value, y: $('#pv-side input[data-key="detail-slope-at:y"]').value };
  manage('detail.slope.move', { slope: S.sel, at }, `detail:${S.sel}`);
};

/** A spot slope: its words beside its point, or a mark where the server has nothing to read; a band to pick it by. */
function slopeDraw(item, s, picked) {
  const [x, y] = pointOf(item.at);
  const words = item.reading ? item.reading.text : item.warnings[0]?.words ?? 'No slope to read.';
  let g = TX(x + 160 * s, y - 120 * s, s, esc(item.reading ? words : `! ${words}`), item.reading ? 'dimt' : 'dimt bad', 220, 'start', ` data-slope-words="${item.reading ? 'value' : 'warning'}"`);
  g += band(s, picked, (look) => `<circle ${look} cx="${n0(x)}" cy="${n0(y)}" r="${n0(220 * s)}"/>`);
  return g;
}

registerKind({
  type: 'slope',
  label: 'Spot slope',
  items: (listing) => listing.slopes,
  draw: slopeDraw,
  anchor: (item) => pointOf(item.at),
  properties: slopeProperties,
  remove: { cmd: 'detail.slope.delete', key: 'slope' },
});

/** The ribbon: the tool in the Annotate tab's Detail panel. */
const slopeRibbon = (config) => annotateButton(config, 'detail-slope');

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'detail-slope', discipline: 'architecture', order: 330, place: (at, event) => placeSlope(at, event) });
register.ribbons({ id: 'detail-slope', order: 73, ribbon: slopeRibbon });
register.hints({ id: 'detail-slope', order: 140, hint: () => (S.tool === 'detail-slope' ? slopeHint() : undefined) });
register.palettes({ id: 'detail-slope', order: 130, palette: () => (S.tool === 'detail-slope' && canEdit() ? slopeToolHtml() : undefined) });
