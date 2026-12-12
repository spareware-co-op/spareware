// Tool: a chosen wall's Constraints, in its properties (plan job 25.5, piece A243), as the other
// program's palette has them (read in its 2027, 12 Dec 2026; construct-standard/02-walls.md):
// Base Constraint (the level its base stands on), Base Offset, Top Constraint ("Unconnected", or
// "Up to level: " and a level), Unconnected Height (typed while the top is unconnected, greyed
// with the height it is built while its top is on a level) and Top Offset (typed while the top is
// on a level, greyed while it is unconnected), and Base Extension Distance after Base Offset and
// Top Extension Distance after Top Offset (job 28.35): how far the type's layers unlocked at their
// bottom and at their top run past the wall's base and top, each greyed while the type has no layer
// unlocked at that edge, as the other program's (read 12 Dec 2026). Each change is one `wall.levels` edit, one undo
// step; the server refuses in words, shown under the rows. Choosing Unconnected keeps the height
// the wall has; choosing a level keeps its top offset, or 0 from an unconnected top. The shape
// arrows of a wall in a section or an elevation send the same command (tools/views/wall-arrows.js).

import { register } from '../../core/registry.js';
import { C, levelIdOf } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { ARC, LAYERED, storedMm } from '../../core/shapes.js';
import { modelLevels } from '../project/levels.js';

const STACKED = 'wall.stacked';
/** The Top Constraint choice of an unconnected top. */
const UNCONNECTED = 'unconnected';

Object.assign(WORDS, { 'wall.levels': 'changed the base and top of' });
Object.assign(STEP_WORDS, { 'wall.levels': 'changing the base and top of a wall' });

/** A wall with a base and a top of its own: layered, curved or stacked. */
const isWall = (el) => [LAYERED, ARC, STACKED].includes(el?.recipe?.op);

/** A length in millimetres as the palette shows it: to a tenth, with its unit. */
const shown = (mm) => `${Math.round(mm * 10) / 10} mm`;

/**
 * A wall's base and top as its record keeps them: its base's level and offset, its top's level and
 * offset (null for an unconnected top), and how high it is: its own height while unconnected, else
 * the height it is built.
 */
function reachOf(piece) {
  const e = piece.el;
  const top = e.props['@top.level'] ?? null;
  const height = e.recipe.args.height;
  const built = piece.shape ? ownHeight(piece) : null;
  return {
    base: levelIdOf(e),
    offset: storedMm(e.props['@level.offset'] ?? 'q0:0'),
    top: typeof height === 'string' ? null : top,
    topOffset: storedMm(e.props['@top.offset'] ?? 'q0:0'),
    height: typeof height === 'string' ? storedMm(height) : built,
  };
}

/** Whether a filled layer runs past the wall's `edge` ('top' or 'bottom'). */
const extendsAt = (layer, edge) => layer?.extends === edge || layer?.extends === 'both';

/**
 * A wall's extension as its record and its filling keep them: which edges a layer of its type is
 * unlocked at (`open`, from the server's filling of its layers), and its Base and Top Extension
 * Distance in millimetres (its recipe's `extension`, each 0 when left out), kept even while no layer
 * is unlocked, when they do nothing.
 */
function extensionOf(piece) {
  const layers = piece.fill?.recipe?.args?.layers;
  const list = Array.isArray(layers) ? layers : [];
  const kept = piece.el.recipe.args.extension ?? {};
  return {
    open: { top: list.some((layer) => extendsAt(layer, 'top')), base: list.some((layer) => extendsAt(layer, 'bottom')) },
    top: kept.top ? storedMm(kept.top) : 0,
    base: kept.base ? storedMm(kept.base) : 0,
    layers: list,
  };
}

/**
 * How far a wall's own top is above its own base: its built box's height, less what its layers
 * unlocked at the top or the bottom add past them. The box runs from the lowest base to the highest
 * top of the layers it keeps (one taken to nothing is gone), so the wall's own height is found from
 * them: the same as the box's for a wall whose layers do not run past it.
 */
function ownHeight(piece) {
  const span = piece.shape.bounds.max[2] - piece.shape.bounds.min[2];
  const ext = extensionOf(piece);
  const lifts = ext.layers.map((layer) => [extendsAt(layer, 'bottom') ? ext.base : 0, extendsAt(layer, 'top') ? ext.top : 0]);
  if (!lifts.length || (!ext.top && !ext.base)) return span;
  let height = span;
  // Which layers are kept depends on the height found; a second pass settles it.
  for (let pass = 0; pass < 2; pass += 1) {
    const kept = lifts.filter(([low, high]) => height + high > low);
    if (!kept.length) return span;
    height = span - Math.max(...kept.map(([, high]) => high)) + Math.min(...kept.map(([low]) => low));
  }
  return height;
}

/** Sends `wall.levels` for the chosen wall, its refusal shown under its Constraints. */
function setReach(id, args) {
  manage('wall.levels', { element: id, ...args }, `wallcon:${id}`);
}

/** The chosen wall's Constraints rows. */
function constraintRows(piece) {
  const e = piece.el;
  if (!isWall(e) || e.id !== S.sel) return undefined;
  const reach = reachOf(piece);
  const levels = modelLevels() || [];
  const off = canEdit() ? '' : ' disabled';
  const options = (chosen) =>
    levels.map((level) => `<option value="${esc(level.id)}"${level.id === chosen ? ' selected' : ''}>${esc(level.name)}</option>`).join('');
  const key = esc(e.id);
  let html = `<span class="lbl">Constraints</span><table class="props" data-wall-constraints="${key}">`;
  html += prow('Base Constraint', `<select class="inp" data-chg="wallconbase" data-key="wallcon-base:${key}" aria-label="Base Constraint"${off}>${options(reach.base)}</select>`);
  html += prow('Base Offset', `<input class="inp" data-chg="wallconoffset" data-key="wallcon-offset:${key}" value="${esc(shown(reach.offset))}" aria-label="Base Offset"${off}>`);
  // Greyed, as the other program's, while no layer of the type is unlocked at that edge.
  const ext = extensionOf(piece);
  html += prow('Base Extension Distance', `<input class="inp" data-chg="wallconbaseext" data-key="wallcon-baseext:${key}" value="${esc(shown(ext.base))}" aria-label="Base Extension Distance"${ext.open.base ? off : ' disabled'}>`);
  const tops = `<option value="${UNCONNECTED}"${reach.top ? '' : ' selected'}>Unconnected</option>${levels
    .map((level) => `<option value="${esc(level.id)}"${level.id === reach.top ? ' selected' : ''}>Up to level: ${esc(level.name)}</option>`)
    .join('')}`;
  html += prow('Top Constraint', `<select class="inp" data-chg="wallcontop" data-key="wallcon-top:${key}" aria-label="Top Constraint"${off}>${tops}</select>`);
  const height = reach.height === null ? '' : shown(reach.height);
  // Greyed, as the other program's: the height while the top is on a level, the offset while it is not.
  html += prow('Unconnected Height', `<input class="inp" data-chg="wallconheight" data-key="wallcon-height:${key}" value="${esc(height)}" aria-label="Unconnected Height"${reach.top ? ' disabled' : off}>`);
  html += prow('Top Offset', `<input class="inp" data-chg="wallcontopoffset" data-key="wallcon-topoffset:${key}" value="${esc(shown(reach.top ? reach.topOffset : 0))}" aria-label="Top Offset"${reach.top ? off : ' disabled'}>`);
  html += prow('Top Extension Distance', `<input class="inp" data-chg="wallcontopext" data-key="wallcon-topext:${key}" value="${esc(shown(ext.top))}" aria-label="Top Extension Distance"${ext.open.top ? off : ' disabled'}>`);
  return `${html}</table>${problem(`wallcon:${e.id}`)}`;
}

const chosenWall = () => (isWall(C.elements.get(S.sel)?.el) ? C.elements.get(S.sel) : null);
CHG.wallconbase = (select) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { level: select.value });
};
CHG.wallconoffset = (input) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { offset: input.value });
  input.blur();
};
CHG.wallcontop = (select) => {
  const piece = chosenWall();
  if (!piece) return;
  if (select.value !== UNCONNECTED) {
    setReach(piece.el.id, { top: select.value });
    return;
  }
  // Unconnected keeps the height the wall is built.
  const { height } = reachOf(piece);
  if (height !== null) setReach(piece.el.id, { height: shown(height) });
};
CHG.wallconheight = (input) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { height: input.value });
  input.blur();
};
CHG.wallcontopoffset = (input) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { top_offset: input.value });
  input.blur();
};
CHG.wallconbaseext = (input) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { base_extension: input.value });
  input.blur();
};
CHG.wallcontopext = (input) => {
  const piece = chosenWall();
  if (piece) setReach(piece.el.id, { top_extension: input.value });
  input.blur();
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.properties({ id: 'wall-constraints', order: 5, properties: (piece) => constraintRows(piece) });

export { extendsAt, extensionOf, isWall as hasReach, ownHeight, reachOf, setReach, shown };
