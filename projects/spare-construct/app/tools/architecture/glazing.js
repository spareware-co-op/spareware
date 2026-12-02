// Tool: sloped glazing (a roof whose type is a sloped glazing type: its grid in the plan and its
// grid in the properties palette; CON-A4-F6-P2, piece A124).

import { late } from '../../core/late.js';
import { entries, register } from '../../core/registry.js';
import { C, api, modelUrl, say } from '../../core/state.js';
import { nearestMm, placementOf } from '../../core/shapes.js';
import { paramsFor, refreshSide } from '../../core/parameters.js';
import { canEdit, manage, plural, problem } from '../../core/problems.js';

// --- Sloped glazing: a roof whose type is a sloped glazing type ---
// A sloped glazing type is a roof type (construct-curtain's `glazing`): the roof tool makes a roof
// of it as of any roof type (`roof.create`, chosen from the model's roof types, `/roof-types`,
// where it is listed with its grid and parts as `glazing`). Where a model has none, the roof tool's
// palette offers to have the server make the default ones through the log (`curtain.defaults`
// with `sloped`). The server fills such a roof with its panels and mullions as its layers, which
// both builders build and the 3D view draws as parts, and lists the grid's lines where they cross
// each face (`/filled/<element>`, `glazing.lines`, in grid steps): the plan draws those lines over
// the roof, as it draws the roof's ridges and hips from the lines the server gave. A selected
// sloped glazing roof's palette shows its type's grid (the bars up the slope, the transoms along it
// and the turn in each face) and changes it there (`curtain.type.spec`, the type's whole grid and
// parts as the server listed them, with the one field changed); what the server works out of it
// (panels, their area, the glazed area, mullions and their length) is read-only beside the roof's
// own. The page works out no grid and checks nothing: a refusal is the server's words.

C.glazingTypes = null; // { key, view } of the open model's roof types, read for their grids
C.madeGlazingDefaults = null; // the model the default sloped glazing types were asked for

const isGlazed = (piece) => piece?.el?.kind === 'roof' && Boolean(piece?.fill?.recipe?.args?.glazing);

/** The open model's roof types with their grids; null until they have come. */
function glazingTypes() {
  if (!C.model) return null;
  const model = C.model.id;
  const key = `${model}/${C.paramsEpoch}`;
  if (C.glazingTypes?.key !== key && C.glazingTypesLoading !== key) {
    C.glazingTypesLoading = key;
    api(`${modelUrl(model)}/roof-types`)
      .then((view) => {
        // An answer to a read a newer one has overtaken is dropped: the newer one's is the types now.
        if (C.glazingTypesLoading !== key) return;
        C.glazingTypesLoading = null;
        C.glazingTypes = { key, view };
        refreshSide();
      })
      .catch(() => {
        // A read that failed is asked again the next time the types are wanted.
        if (C.glazingTypesLoading === key) C.glazingTypesLoading = null;
      });
  }
  return C.glazingTypes?.key.startsWith(`${model}/`) ? C.glazingTypes.view : null;
}

/** The point `[x, y, z]` in grid steps, in whole millimetres in plan. */
const planPoint = (p) => [nearestMm(p[0]), nearestMm(p[1])];

/** Whether the plan shows something in its place, as the core asks before it draws the elements. */
const replaced = () => entries('layers').some((layer) => layer.replaces?.());

/**
 * Over the elements: each sloped glazing roof's grid lines where they cross its faces, as the server
 * listed them in its filled recipe, for every roof the plan draws.
 */
function gridInPlan() {
  if (replaced()) return '';
  let shapes = '';
  for (const piece of C.elements.values()) {
    if (!isGlazed(piece) || !piece.shape || late.hiddenInThisView(piece.el)) continue;
    const { x, y } = placementOf(piece.el);
    let group = '';
    for (const line of piece.fill.recipe.args.glazing.lines ?? []) {
      const [a, b] = [line.from, line.to].map(planPoint);
      group += `<line class="roof-line glazing-line" data-glazing-line x1="${x + a[0]}" y1="${y + a[1]}" x2="${x + b[0]}" y2="${y + b[1]}"/>`;
    }
    // Drawn over the roof but never picked: a click there picks the roof under it.
    shapes += `<g class="glazing-grid" data-glazing="${esc(piece.el.id)}" pointer-events="none">${group}</g>`;
  }
  return shapes;
}

/** Has the server make its default sloped glazing types, once for a model. */
function makeDefaultGlazing() {
  if (!canEdit() || C.madeGlazingDefaults === C.model.id) return;
  C.madeGlazingDefaults = C.model.id;
  manage('curtain.defaults', { sloped: true }, 'glazing-tool');
}
ACT.stackglazingdefaults = () => makeDefaultGlazing();

/** Under the roof tool's options: how a roof is glazed, and the defaults where there are none. */
function glazingToolHtml() {
  const view = glazingTypes();
  if (!view) return '';
  const glazed = view.types.filter((t) => t.glazing);
  if (!glazed.length) {
    return `<p class="pad small muted" data-glazing-tool="none">Sloped glazing is a roof of a sloped glazing type, and this model has none yet.</p><div class="pad"><button class="btn sm" data-act="stackglazingdefaults" data-key="glazing-defaults">Make the sloped glazing types</button></div>${problem('glazing-tool')}`;
  }
  return `<p class="pad small muted" data-glazing-tool="${glazed.length}">For sloped glazing, choose a sloped glazing type (${esc(glazed.map((t) => t.name).join(', '))}): each face of the roof carries its grid, panels and mullions.</p>`;
}

/** A layout as a sentence, from what the server listed. */
function layoutWords(layout) {
  if (layout.layout === 'spacing') return `Every ${layout.spacing}, from the ${layout.justify}`;
  if (layout.layout === 'count') return `${plural(layout.count, 'equal panel')}`;
  if (layout.layout === 'most') return `Panels at most ${layout.spacing} wide`;
  return 'None';
}

/** A selected sloped glazing roof's grid: its type's, changed there for every roof of the type. */
function glazingGrid(piece) {
  const view = glazingTypes();
  const own = paramsFor(piece)?.type?.id;
  const type = view?.types.find((t) => t.id === own && t.glazing);
  if (!type) return '';
  const spec = type.glazing;
  const editable = canEdit();
  const spacing = (direction, label) => {
    const layout = spec[direction];
    const words = esc(layoutWords(layout));
    if (!editable || layout.layout !== 'spacing') return words;
    return `<input class="inp" data-chg="stackglazingspacing" data-a="${direction}" data-key="glazing-${direction}" value="${esc(layout.spacing)}" aria-label="${esc(label)}"> <span class="faint">from the ${esc(layout.justify)}</span>`;
  };
  let html = `<span class="lbl">Glazing grid, of ${esc(type.name)}</span><table class="props" data-glazing-grid="${esc(type.id)}">`;
  html += prow('Bars up the slope', spacing('vertical', 'Spacing of the bars up the slope'));
  html += prow('Transoms along it', spacing('horizontal', 'Spacing of the transoms along the slope'));
  const turn = spec.angle ?? '0°';
  html += prow('Turned in each face', editable
    ? `<input class="inp" data-chg="stackglazingangle" data-key="glazing-angle" value="${esc(turn)}" aria-label="How far the grid is turned in each face, in degrees">`
    : esc(turn));
  const lines = piece.fill?.recipe?.args?.glazing?.lines?.length ?? 0;
  html += prow('Grid lines', `<span class="mono" data-glazing-lines>${lines}</span>`);
  html += '</table>';
  return html + problem('glazing-edit');
}

/**
 * Sends the selected roof's type's grid with one field changed: the type as the server listed it
 * since the last change to any type, never an older listing (which would send back what another
 * person has changed since); until it has come again, nothing is sent and the person is told.
 */
function changeGrid(change) {
  const piece = C.elements.get(S.sel);
  if (C.glazingTypes?.key !== `${C.model?.id}/${C.paramsEpoch}`) {
    say('The grid is being read again: change it once it shows.');
    glazingTypes();
    return;
  }
  const view = glazingTypes();
  const own = piece && paramsFor(piece)?.type?.id;
  const type = view?.types.find((t) => t.id === own && t.glazing);
  if (!type) return;
  const spec = JSON.parse(JSON.stringify(type.glazing));
  change(spec);
  manage('curtain.type.spec', { type: type.id, spec }, 'glazing-edit');
}
CHG.stackglazingspacing = (input) => {
  const { a: direction } = input.dataset;
  const value = input.value.trim();
  if (!value) return;
  changeGrid((spec) => {
    spec[direction].spacing = value;
  });
  input.blur();
};
CHG.stackglazingangle = (input) => {
  const value = input.value.trim();
  changeGrid((spec) => {
    if (value === '' || /^-?0+(\.0*)?°?$/.test(value)) delete spec.angle;
    else spec.angle = value;
  });
  input.blur();
};

/**
 * The properties palette's part: the roof tool's own part (`late.roofPalette`) with this under it,
 * while the roof tool is in use or a sloped glazing roof is selected; nothing otherwise, so the
 * roof tool answers as it always has.
 */
function glazingPalette(piece) {
  let mine = '';
  if (S.tool === 'roof' && canEdit()) mine = glazingToolHtml();
  else if (isGlazed(piece) && !(S.tool === 'wall' && canEdit())) mine = glazingGrid(piece);
  else return undefined;
  return `${late.roofPalette(piece) || ''}${mine}`;
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md): its
// palette part is asked just before the roof tool's, and holds the roof tool's own above its own.
register.palettes({ id: 'glazing', order: 19, palette: (piece) => glazingPalette(piece) });
register.layers({ id: 'glazing', order: 20, over: () => gridInPlan() });
