// Tool: Filled Region (and Masking Region).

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

// --- Filled Region ---
// A filled region is a closed boundary sketched in one view, with a fill pattern (hatched in a
// colour, by name from the drawing's table) and a line style for its boundary, or none; a masking
// region is the same shape, opaque, hiding what is under it. Made by `detail.region.create` from
// the corners clicked (closed on the first corner, or with Enter), changed in the properties
// palette (`detail.region.fill`, `detail.region.style`, `detail.region.points`), deleted with
// Delete (`detail.region.delete`). The server draws it over that view's model, hatched exactly,
// and works its area out from the corners each time; this page shows what it says (the area, in
// the person's units) and checks nothing: a boundary that crosses itself or has no area is the
// server's refusal, in its words, under the options.

// kind: filled or masking; pattern, colour: the fill of new filled regions; boundary: their
// boundary's line style ('' for none); picks: the corners clicked so far.
const RG = { kind: 'filled', pattern: 'insulation', colour: '#0000ff', boundary: 'builtin:standard', picks: [] };
C.detailRegion = RG; // the browser test reads this

DTOOLS.architecture.push(['detail-region', 'Filled Region', 'shape', 'Click the corners of its boundary and close it on the first corner or with Enter; choose its pattern in the properties palette.']);
TOOLNAME['detail-region'] = 'filled region';
Object.assign(WORDS, {
  'detail.region.create': 'drew a region',
  'detail.region.points': 'changed the corners of a region',
  'detail.region.style': 'changed the boundary of a region',
  'detail.region.fill': 'changed the fill of a region',
  'detail.region.delete': 'deleted a region',
});
Object.assign(STEP_WORDS, {
  'detail.region.create': 'drawing a region',
  'detail.region.points': 'changing the corners of a region',
  'detail.region.style': 'changing the boundary of a region',
  'detail.region.fill': 'changing the fill of a region',
  'detail.region.delete': 'deleting a region',
});

const sketching = () => S.tool === 'detail-region' && RG.picks.length > 0;
const noun = () => (RG.kind === 'masking' ? 'Masking region' : 'Filled region');

function regionHint() {
  if (!C.openView) return `<b>${noun()}:</b> open a plan view in the project browser first: a region belongs to one view.`;
  return RG.picks.length < 3
    ? `<b>${noun()}:</b> pick ${RG.picks.length ? 'the next corner' : 'the first corner'}${RG.picks.length ? ` (${RG.picks.length} picked)` : ''}. Esc to stop.`
    : `<b>${noun()}:</b> ${RG.picks.length} corners. Pick another, or close it on the first corner or with Enter. Esc to stop.`;
}

/** The region the corners make is sent. */
function closeRegion() {
  if (RG.picks.length < 3) {
    say('A region needs at least three corners.');
    return;
  }
  const args = { region: newId('FR'), view: C.openView, kind: RG.kind, outline: RG.picks.map(typedPoint) };
  if (RG.kind === 'filled') Object.assign(args, { pattern: RG.pattern, colour: RG.colour });
  args.boundary = RG.boundary || null;
  RG.picks = [];
  manage('detail.region.create', args, 'detail-region');
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** A click in the plan with the tool: the next corner; the first again closes the region. */
function placeRegion(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a region belongs to one view.');
    return;
  }
  const corner = snapped(at, { from: RG.picks.at(-1) });
  const [first] = RG.picks;
  if (RG.picks.length >= 3 && first[0] === corner[0] && first[1] === corner[1]) {
    closeRegion();
    return;
  }
  RG.picks.push(corner);
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The corners clicked so far, and the edge being drawn to the pointer. */
function regionSketch(s) {
  if (S.tool !== 'detail-region') {
    RG.picks = [];
    return '';
  }
  if (!RG.picks.length) return '';
  let svg = RG.picks.length > 1 ? PL(RG.picks, 'ln ap detail-sketch') : '';
  if (DL.hover) svg += PL([RG.picks.at(-1), DL.hover, RG.picks[0]], 'ln fn dsh detail-sketch');
  for (const [i, [x, y]] of RG.picks.entries()) svg += `<circle class="apf detail-sketch" data-detail-pick="${i}" cx="${n0(x)}" cy="${n0(y)}" r="${n0(60 * s)}"/>`;
  return svg;
}
registerSketch(sketching, () => RG.picks.at(-1) ?? null);

document.addEventListener('keydown', (event) => {
  if (!sketching() || event.target.closest?.('input,textarea,select,button')) return;
  if (event.key === 'Escape') {
    event.preventDefault(); // this Esc ends the outline alone
    RG.picks = [];
    $('#hint').innerHTML = hint();
    refreshSide();
    queueDraw();
  } else if (event.key === 'Enter') {
    event.preventDefault();
    closeRegion();
  }
});

/** A select of the drawing's fill patterns, `current` chosen. */
function patternSelect(key, change, current) {
  const options = (DL.listing?.patterns ?? []).map((name) => `<option value="${esc(name)}"${name === current ? ' selected' : ''}>${esc(name)}</option>`).join('');
  return `<select class="inp" data-chg="${change}" data-key="${key}" aria-label="Fill pattern">${options}</select>`;
}

/** The options while the tool is in hand. */
function regionToolHtml() {
  let html = typeSel('shape', 'Region', `<b>New ${noun().toLowerCase()}</b>`);
  if (!C.openView) return `${html}<p class="pad small faint" data-detail-tool="no-view">Open a plan view in the project browser first: a region belongs to one view.</p>`;
  const kind = (value, text) => `<option value="${value}"${RG.kind === value ? ' selected' : ''}>${text}</option>`;
  html += '<table class="props">';
  html += prow('Kind', `<select class="inp" data-chg="stackdtlregionkind" data-key="detail-region-kind" aria-label="Kind of region">${kind('filled', 'Filled, with a pattern')}${kind('masking', 'Masking, opaque')}</select>`);
  if (RG.kind === 'filled') {
    html += prow('Pattern', patternSelect('detail-region-pattern', 'stackdtlregionpattern', RG.pattern));
    html += prow('Colour', `<input type="color" class="inp" data-chg="stackdtlregioncolour" data-key="detail-region-colour" value="${esc(RG.colour)}" aria-label="Colour of the pattern lines">`);
  }
  html += prow('Boundary', styleSelect('detail-region-boundary', 'stackdtlregionboundary', RG.boundary, 'Line style of the boundary', 'No line'));
  const corners = RG.picks.length ? `${RG.picks.length} picked` : 'None yet';
  html += `${prow('Corners', `<span data-detail-corners>${corners}</span>`)}</table>`;
  html += '<p class="pad small muted">Click the corners of its boundary, then close it on the first corner or press Enter.</p>';
  if (RG.picks.length >= 3) html += '<div class="pad"><button class="btn sm" data-act="stackdtlregionclose" data-key="detail-region-close">Close the region</button></div>';
  return html + problem('detail-region');
}

CHG.stackdtlregionkind = (select) => {
  RG.kind = select.value;
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
};
CHG.stackdtlregionpattern = (select) => {
  RG.pattern = select.value;
  refreshSide();
};
CHG.stackdtlregioncolour = (input) => {
  RG.colour = input.value;
  refreshSide();
};
CHG.stackdtlregionboundary = (select) => {
  RG.boundary = select.value;
  refreshSide();
};
ACT.stackdtlregionclose = () => closeRegion();

/** A picked region: its area as the server works it out, its fill, its boundary and its corners. */
function regionProperties(item) {
  const claim = heldClaim(item.id);
  const masking = item.kind === 'masking';
  let html = typeSel('shape', masking ? 'Masking region' : 'Filled region', `<b>${esc(item.id)}</b>`);
  html += `<table class="props" data-detail-region="${esc(item.id)}">`;
  html += prow('Area', `<span data-detail-area>${esc(item.area_text)}</span>${item.area_exact ? '' : ' <span class="small faint">(nearest step)</span>'}`);
  if (!masking) {
    if (canEdit()) {
      html += prow('Pattern', patternSelect('detail-region-own-pattern', 'stackdtlownfill', item.pattern));
      html += prow('Colour', `<input type="color" class="inp" data-chg="stackdtlownfill" data-key="detail-region-own-colour" value="${esc(item.colour ?? '#000000')}" aria-label="Colour of the pattern lines">`);
    } else {
      html += prow('Pattern', esc(item.pattern ?? ''));
    }
  }
  html += canEdit()
    ? prow('Boundary', styleSelect('detail-region-own-boundary', 'stackdtlownboundary', item.boundary ?? '', 'Line style of the boundary', 'No line'))
    : prow('Boundary', esc(item.boundary ?? 'No line'));
  for (const [i, p] of item.outline.entries()) {
    const input = (axis) => `<input class="inp" size="9" data-chg="stackdtlcorner" data-key="detail-region-corner:${i}:${axis}" value="${esc(typedLength(p[axis]))}" aria-label="Corner ${i + 1} ${axis}"${canEdit() ? '' : ' disabled'}>`;
    html += prow(`Corner ${i + 1}`, `x ${input('x')} y ${input('y')}`);
  }
  html += `${prow('Claimed by', claim ? esc(claim.name) : 'Nobody')}</table>`;
  if (canEdit()) html += '<p class="pad small faint">Delete removes it. Move, copy, rotate and mirror work on it as on any element.</p>';
  return html + problem(`detail:${item.id}`);
}

CHG.stackdtlownfill = () => {
  if (!canEdit() || !S.sel) return;
  const pattern = $('#pv-side select[data-key="detail-region-own-pattern"]')?.value;
  const colour = $('#pv-side input[data-key="detail-region-own-colour"]')?.value;
  manage('detail.region.fill', { region: S.sel, pattern, colour }, `detail:${S.sel}`);
};
CHG.stackdtlownboundary = (select) => {
  if (!canEdit() || !S.sel) return;
  manage('detail.region.style', { region: S.sel, boundary: select.value || null }, `detail:${S.sel}`);
};
CHG.stackdtlcorner = () => {
  const region = DL.listing?.regions.find((r) => r.id === S.sel);
  if (!canEdit() || !region) return;
  const typed = (i) => ({ x: $(`#pv-side input[data-key="detail-region-corner:${i}:x"]`).value, y: $(`#pv-side input[data-key="detail-region-corner:${i}:y"]`).value });
  manage('detail.region.points', { region: region.id, outline: region.outline.map((_, i) => typed(i)) }, `detail:${region.id}`);
};

/** What a picked region is drawn as, to be picked by: a band along its boundary, and its halo. */
function regionDraw(item, s, picked) {
  const corners = item.outline.map(pointOf);
  return band(s, picked, (look) => `<polygon ${look} points="${corners.map(([x, y]) => `${n0(x)},${n0(y)}`).join(' ')}"/>`);
}

registerKind({
  type: 'region',
  label: 'Region',
  items: (listing) => listing.regions,
  draw: regionDraw,
  anchor: (item) => pointOf(item.outline[0]),
  properties: regionProperties,
  remove: { cmd: 'detail.region.delete', key: 'region' },
});

/** The ribbon: the tool in the Annotate tab's Detail panel. */
const regionRibbon = (config) => annotateButton(config, 'detail-region');

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'detail-region', discipline: 'architecture', order: 310, place: (at) => placeRegion(at) });
register.ribbons({ id: 'detail-region', order: 71, ribbon: regionRibbon });
register.hints({ id: 'detail-region', order: 120, hint: () => (S.tool === 'detail-region' ? regionHint() : undefined) });
register.palettes({ id: 'detail-region', order: 110, palette: () => (S.tool === 'detail-region' && canEdit() ? regionToolHtml() : undefined) });
register.layers({ id: 'detail-region-sketch', order: 72, over: (scale) => regionSketch(scale) });
