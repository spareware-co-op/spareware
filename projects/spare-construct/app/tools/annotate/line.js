// Tool: Detail Line.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedLength } from '../architecture/grid.js';
import { DL, annotateButton, band, pointOf, registerKind, registerSketch, styleSelect, typedPoint } from './detail.js';

// --- Detail Line ---
// A detail line is a straight line or an arc drawn in one view, in one of the project's line styles
// (the six built in and the document's own: the listing names them), by `detail.line.create`; it is
// drawn by the server over that view's model and shows in no other view. The tool takes two clicks
// for a straight line, or three for an arc (its centre, then where it starts, then where it ends:
// anticlockwise from the start). A picked line has its style changed (`detail.line.style`) and its
// points edited as typed lengths (`detail.line.points`) in the properties palette; Delete removes
// it (`detail.line.delete`). The page checks nothing: a line of no length, an arc whose ends are
// not on its circle and the rest are the server's refusals, in its words, under the options.

// style: the line style new lines take; shape: straight or arc; picks: the points clicked so far.
const LN = { style: 'builtin:standard', shape: 'straight', picks: [] };
C.detailLine = LN; // the browser test reads this

DTOOLS.architecture.push(['detail-line', 'Detail Line', 'detail', 'Click its start and its end in the view; choose its style in the properties palette.']);
TOOLNAME['detail-line'] = 'detail line';
Object.assign(WORDS, {
  'detail.line.create': 'drew a detail line',
  'detail.line.points': 'changed the points of a detail line',
  'detail.line.style': 'gave a detail line a style',
  'detail.line.delete': 'deleted a detail line',
});
Object.assign(STEP_WORDS, {
  'detail.line.create': 'drawing a detail line',
  'detail.line.points': 'changing the points of a detail line',
  'detail.line.style': 'giving a detail line a style',
  'detail.line.delete': 'deleting a detail line',
});

const need = () => (LN.shape === 'arc' ? 3 : 2);
const sketching = () => S.tool === 'detail-line' && LN.picks.length > 0;

function lineHint() {
  if (!C.openView) return '<b>Detail line:</b> open a plan view in the project browser first: a detail line belongs to one view.';
  const words = LN.shape === 'arc' ? ['the arc’s centre', 'where it starts', 'where it ends'] : ['its start', 'its end'];
  return `<b>Detail line:</b> pick ${words[LN.picks.length]}. Esc to stop.`;
}

/** A click in the plan with the tool: the next point, and the line when it has all of them. */
function placeLine(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a detail line belongs to one view.');
    return;
  }
  LN.picks.push(snapped(at, { from: LN.picks.at(-1) }));
  if (LN.picks.length === need()) {
    const [a, b, c] = LN.picks;
    const curve = LN.shape === 'arc' ? { kind: 'arc', centre: typedPoint(a), start: typedPoint(b), end: typedPoint(c) } : { kind: 'straight', start: typedPoint(a), end: typedPoint(b) };
    LN.picks = [];
    const args = { line: newId('DL'), view: C.openView, curve };
    if (LN.style) args.style = LN.style;
    manage('detail.line.create', args, 'detail-line');
  }
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The points clicked so far, and the line they make up to the pointer. */
function lineSketch(s) {
  if (S.tool !== 'detail-line') {
    LN.picks = [];
    return '';
  }
  if (!LN.picks.length) return '';
  const through = DL.hover ? [...LN.picks, DL.hover] : LN.picks;
  let svg = through.length > 1 ? PL(through, 'ln fn dsh detail-sketch') : '';
  for (const [i, [x, y]] of LN.picks.entries()) svg += `<circle class="apf detail-sketch" data-detail-pick="${i}" cx="${n0(x)}" cy="${n0(y)}" r="${n0(60 * s)}"/>`;
  return svg;
}
registerSketch(sketching, () => LN.picks.at(-1) ?? null);

document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || !sketching()) return;
  event.preventDefault(); // this Esc ends the line alone
  LN.picks = [];
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
});

/** The options while the tool is in hand. */
function lineToolHtml() {
  let html = typeSel('detail', 'Detail Line', '<b>New detail line</b>');
  if (!C.openView) return `${html}<p class="pad small faint" data-detail-tool="no-view">Open a plan view in the project browser first: a detail line belongs to one view.</p>`;
  const shape = (value, text) => `<option value="${value}"${LN.shape === value ? ' selected' : ''}>${text}</option>`;
  html += '<table class="props">';
  html += prow('Shape', `<select class="inp" data-chg="stackdtlshape" data-key="detail-line-shape" aria-label="Shape of new detail lines">${shape('straight', 'Straight')}${shape('arc', 'Arc')}</select>`);
  html += prow('Line style', styleSelect('detail-line-style', 'stackdtltoolstyle', LN.style, 'Line style of new detail lines'));
  html += '</table>';
  html += `<p class="pad small muted">${LN.shape === 'arc' ? 'Click the arc’s centre, then where it starts, then where it ends: it runs anticlockwise from its start.' : 'Click its start, then its end.'}</p>`;
  return html + problem('detail-line');
}

CHG.stackdtlshape = (select) => {
  LN.shape = select.value;
  LN.picks = [];
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
};
CHG.stackdtltoolstyle = (select) => {
  LN.style = select.value;
  refreshSide();
};

/** A picked line: its style and its points. */
function lineProperties(item) {
  const claim = heldClaim(item.id);
  const labels = item.kind === 'arc' ? ['Centre', 'Start', 'End'] : ['Start', 'End'];
  let html = typeSel('detail', 'Detail line', `<b>${esc(item.id)}</b>`);
  html += `<table class="props" data-detail-line="${esc(item.id)}">${prow('Shape', item.kind === 'arc' ? 'Arc' : 'Straight')}`;
  if (canEdit()) html += prow('Line style', styleSelect('detail-line-own-style', 'stackdtllinestyle', item.style, 'Line style'));
  else html += prow('Line style', esc((DL.listing?.styles ?? []).find((s) => s.style === item.style)?.name ?? item.style));
  for (const [i, p] of item.points.entries()) {
    const input = (axis) => `<input class="inp" size="9" data-chg="stackdtlpoint" data-key="detail-line-point:${i}:${axis}" value="${esc(typedLength(p[axis]))}" aria-label="${labels[i]} ${axis}"${canEdit() ? '' : ' disabled'}>`;
    html += prow(labels[i], `x ${input('x')} y ${input('y')}`);
  }
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it. Move, copy, rotate and mirror work on it as on any element.</p>';
  return html + problem(`detail:${item.id}`);
}

CHG.stackdtllinestyle = (select) => {
  if (!canEdit() || !S.sel) return;
  manage('detail.line.style', { line: S.sel, style: select.value }, `detail:${S.sel}`);
};
CHG.stackdtlpoint = () => {
  const line = DL.listing?.lines.find((l) => l.id === S.sel);
  if (!canEdit() || !line) return;
  const typed = (i) => ({ x: $(`#pv-side input[data-key="detail-line-point:${i}:x"]`).value, y: $(`#pv-side input[data-key="detail-line-point:${i}:y"]`).value });
  const points = line.points.map((_, i) => typed(i));
  const curve = line.kind === 'arc' ? { kind: 'arc', centre: points[0], start: points[1], end: points[2] } : { kind: 'straight', start: points[0], end: points[1] };
  manage('detail.line.points', { line: line.id, curve }, `detail:${line.id}`);
};

/** What a picked line is drawn as, to be picked by: a band along it, and its halo. */
function lineDraw(item, s, picked) {
  const p = item.points.map(pointOf);
  if (item.kind === 'arc') {
    const [[cx, cy], [sx, sy], [ex, ey]] = p;
    const r = Math.hypot(sx - cx, sy - cy);
    // Anticlockwise from the start to the end, on the page's y that points up the drawing.
    const cross = (sx - cx) * (ey - cy) - (sy - cy) * (ex - cx);
    const dot = (sx - cx) * (ex - cx) + (sy - cy) * (ey - cy);
    const turn = Math.atan2(cross, dot);
    const large = (turn < 0 ? turn + 2 * Math.PI : turn) > Math.PI ? 1 : 0;
    return band(s, picked, (look) => `<path ${look} d="M ${n0(sx)} ${n0(sy)} A ${n0(r)} ${n0(r)} 0 ${large} 1 ${n0(ex)} ${n0(ey)}"/>`);
  }
  return band(s, picked, (look) => `<line ${look} x1="${n0(p[0][0])}" y1="${n0(p[0][1])}" x2="${n0(p[1][0])}" y2="${n0(p[1][1])}"/>`);
}

registerKind({
  type: 'line',
  label: 'Detail line',
  items: (listing) => listing.lines,
  draw: lineDraw,
  anchor: (item) => pointOf(item.points[0]),
  properties: lineProperties,
  remove: { cmd: 'detail.line.delete', key: 'line' },
});

/** The ribbon: the tool in the Annotate tab's Detail panel. */
const lineRibbon = (config) => annotateButton(config, 'detail-line');

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'detail-line', discipline: 'architecture', order: 300, place: (at) => placeLine(at) });
register.ribbons({ id: 'detail-line', order: 70, ribbon: lineRibbon });
register.hints({ id: 'detail-line', order: 110, hint: () => (S.tool === 'detail-line' ? lineHint() : undefined) });
register.palettes({ id: 'detail-line', order: 100, palette: () => (S.tool === 'detail-line' && canEdit() ? lineToolHtml() : undefined) });
register.layers({ id: 'detail-line-sketch', order: 71, over: (scale) => lineSketch(scale) });
