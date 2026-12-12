// Tools: Trim/Extend and Split (plan job 25.7, piece A222; construct-standard 08, "Trim/Extend",
// "Split Element" and "Split with Gap"). Five buttons in the Modify tab's Modify panel, each a tool
// that stays on after each pick until Esc or another tool, as the sheet reads them:
// - Trim/Extend to Corner (TR): click two walls, each on the part to keep; both run to where their
//   lines meet. Then the next pair.
// - Trim/Extend Single Element: pick the boundary (a wall's line, a grid line, a reference plane or
//   a detail line), then a wall on the part to keep; it runs to the boundary's line. The next click
//   picks a new boundary; Ctrl held on the wall's click keeps the boundary.
// - Trim/Extend Multiple Elements: pick the boundary, then each wall to run to it; the boundary
//   stays until Esc.
// - Split Element (SL): a click on a wall cuts it there. Its tab, "Modify | Split", holds Delete
//   Inner Segment: on, two clicks on one wall cut away the part between them.
// - Split with Gap: a click on a wall cuts it with a gap of the options bar's Joint Gap (25 mm at
//   first) centred there.
// A pick on the part to keep is sent as that point (`keep`), a boundary as its two points (`line`),
// a cut at the click on the plan's snap (`at`, `to`, `gap`): `modify.trim` and `modify.split`
// (construct-model's FORMAT.md, "Modify"), each one entry in the log, so one undo. The server does
// every bit of the geometry and refuses in words what it will not do; the refusal shows in the
// tool's panel as for every Modify tool. The server trims and splits straight walls; a pick on
// anything else is turned away here, in words.
//
// Esc lets go of a pick held (a corner's first wall, a boundary, an inner segment's first point),
// then ends the tool.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { hint, snap } from '../../core/plan.js';
import { LAYERED } from '../../core/shapes.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { refreshSide } from '../../core/parameters.js';
import { drawOptionsBar } from '../../core/options-bar.js';
import { LABELS, V, describe, hintOf, lengthOf, modifyRibbon, modifyTab } from './common.js';
import { idUnder, lineAt, typedLine, typedPoint } from './lines.js';

describe('trim', 'trimmed or extended', 'a trim');
describe('trimone', 'trimmed or extended', 'a trim');
describe('trimmany', 'trimmed or extended', 'a trim');
describe('split', 'split', 'a split');
describe('splitgap', 'split', 'a split');

/** Where the server's refusal shows, as for every Modify tool. */
const WHERE = 'modify';
const TRIMS = ['trim', 'trimone', 'trimmany'];
const SPLITS = ['split', 'splitgap'];

/** What the tool in use holds between clicks, in `S.pend` (which the core clears when the tool changes). */
const held = () => (TRIMS.includes(S.tool) || SPLITS.includes(S.tool) ? (S.pend?.trim ?? null) : null);
const hold = (what) => {
  S.pend = what ? { trim: what } : null;
  $('#hint').innerHTML = hint();
  // The panel says what is held: drawn again now, not at the next thing that redraws it.
  refreshSide();
};

/** The straight wall a press landed on, or the words saying why there is none. */
function wallUnder(event) {
  const id = idUnder(event);
  const piece = id ? C.elements.get(id) : null;
  if (!piece) return { why: 'Click a wall.' };
  if (piece.el.recipe.op !== LAYERED) return { why: 'Only straight walls can be trimmed, extended or split yet.' };
  return { id };
}

/** A click's point on the plan's snap, as a typed point: where a cut goes. */
const snapped = (at) => typedPoint({ x: snap(at.x), y: snap(at.y) });

function trimCorner(at, event) {
  const wall = wallUnder(event);
  if (wall.why) {
    say(wall.why);
    return;
  }
  const first = held();
  if (!first) {
    hold({ id: wall.id, keep: typedPoint(at) });
    return;
  }
  if (first.id === wall.id) {
    say('Pick a second wall, on the part of it to keep.');
    return;
  }
  manage('modify.trim', { walls: [{ element: first.id, keep: first.keep }, { element: wall.id, keep: typedPoint(at) }] }, WHERE);
  hold(null);
}

function trimToBoundary(at, event) {
  const boundary = held();
  if (!boundary) {
    const picked = lineAt(event, at, { prefer: 'centres' });
    if (picked.why) {
      say(picked.why);
      return;
    }
    hold({ id: picked.id, line: typedLine(picked.points) });
    return;
  }
  const wall = wallUnder(event);
  if (wall.why) {
    say(wall.why);
    return;
  }
  if (wall.id === boundary.id) {
    say('Pick a wall other than the boundary, on the part of it to keep.');
    return;
  }
  manage('modify.trim', { walls: [{ element: wall.id, keep: typedPoint(at) }], line: boundary.line }, WHERE);
  // Single picks a new boundary next, unless Ctrl was held; Multiple keeps it until Esc.
  if (S.tool === 'trimone' && !event.ctrlKey) hold(null);
}

function split(at, event) {
  const wall = wallUnder(event);
  if (wall.why) {
    say(wall.why);
    return;
  }
  const args = { element: wall.id, at: snapped(at), piece: newId('W') };
  if (S.tool === 'splitgap') {
    if (!(lengthOf(V.splitGap) > 0)) {
      say('Type the Joint Gap as a length above zero: 25, 25 mm or 0.025 m.');
      return;
    }
    manage('modify.split', { ...args, gap: V.splitGap }, WHERE);
    return;
  }
  if (!V.splitInner) {
    manage('modify.split', args, WHERE);
    return;
  }
  // Delete Inner Segment: the first click is held, the second on the same wall cuts the part between away.
  const first = held();
  if (!first) {
    hold({ id: wall.id, at: args.at });
    return;
  }
  if (first.id !== wall.id) {
    say('Click the same wall again: the part between the two clicks is cut away.');
    return;
  }
  manage('modify.split', { element: wall.id, at: first.at, to: args.at, piece: args.piece }, WHERE);
  hold(null);
}

function place(at, event) {
  if (!canEdit()) return;
  if (S.tool === 'trim') trimCorner(at, event);
  else if (TRIMS.includes(S.tool)) trimToBoundary(at, event);
  else split(at, event);
}

// Esc lets go of what is held first; a second Esc ends the tool, as the core's Esc does.
document.addEventListener(
  'keydown',
  (event) => {
    if (event.key !== 'Escape' || !held()) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    hold(null);
  },
  true,
);

hintOf('trim', () =>
  held()
    ? '<b>Trim/Extend to Corner:</b> click the second wall, on the part to keep. Esc to start again.'
    : '<b>Trim/Extend to Corner:</b> click the first wall, on the part to keep.',
);
const boundaryHint = (tool, then) => () =>
  held()
    ? `<b>${LABELS[tool]}:</b> ${then} Esc to pick another boundary.`
    : `<b>${LABELS[tool]}:</b> click the boundary: a wall, a grid line, a reference plane or a detail line.`;
hintOf('trimone', boundaryHint('trimone', 'click the wall to run to it, on the part to keep; hold Ctrl to keep the boundary for the next.'));
hintOf('trimmany', boundaryHint('trimmany', 'click each wall to run to it, on the part to keep.'));
hintOf('split', () =>
  held() ? '<b>Split Element:</b> click the same wall again: the part between is cut away. Esc to start again.' : '<b>Split Element:</b> click a wall where to cut it.',
);
hintOf('splitgap', () => '<b>Split with Gap:</b> click a wall where the gap goes.');

// Split's tab: its Adjustments panel, Delete Inner Segment (a toggle, off at first).
const splitTab = () => ({
  label: 'Split',
  panels: [
    {
      label: 'Adjustments',
      items: [{ label: 'Delete Inner Segment', icon: 'split', act: 'stacksplitinner', pressed: V.splitInner, tip: 'Two clicks on one wall cut away the part between them.' }],
    },
  ],
});
ACT.stacksplitinner = () => {
  V.splitInner = !V.splitInner;
  hold(null);
  renderRibbon();
};

// Split with Gap's options bar: the Joint Gap, a typed length.
const gapOptions = () =>
  canEdit()
    ? `<label>Joint Gap<input class="inp" data-key="modify-splitGap" data-chg="stacksplitgap" value="${esc(V.splitGap)}" aria-label="Joint Gap"></label>`
    : undefined;
CHG.stacksplitgap = (input) => {
  if (lengthOf(input.value) > 0) V.splitGap = input.value;
  else say('Type the Joint Gap as a length above zero: 25, 25 mm or 0.025 m.');
  drawOptionsBar();
};

/** Each tool's panel: its name, what it holds, and the server's refusal. */
function trimPanel() {
  const tool = S.tool;
  if (!(TRIMS.includes(tool) || SPLITS.includes(tool)) || !canEdit()) return undefined;
  const what = tool === 'trim' ? 'First wall' : TRIMS.includes(tool) ? 'Boundary' : 'First point';
  const row = tool === 'splitgap' || (tool === 'split' && !V.splitInner) ? '' : prow(what, held() ? '<span data-trim-held>picked</span>' : '<span class="faint">None yet: click one</span>');
  return `${typeSel(tool, 'Modify', `<b>${LABELS[tool]}</b>`)}<table class="props" data-modify-tool="${tool}">${row}</table>${problem(WHERE)}`;
}

const tools = [
  ['trim', 210, modifyTab('trim')],
  ['trimone', 211, modifyTab('trimone')],
  ['trimmany', 212, modifyTab('trimmany')],
  ['split', 213, splitTab],
  ['splitgap', 214, modifyTab('splitgap')],
];
for (const [id, order, tab] of tools) {
  register.tools({ id, discipline: 'architecture', order, place, tab, commands: [id.startsWith('trim') ? 'modify.trim' : 'modify.split'], ...(id === 'splitgap' ? { options: gapOptions } : {}) });
  register.ribbons({ id, order: 1170 + order - 210, ribbon: (config) => modifyRibbon(config, id) });
}
register.palettes({ id: 'trim', order: 270, palette: trimPanel });
// The two letters of the sheet: TR and SL start the tools, as a press of their buttons does.
const start = (tool) => () => ACT.dtool({ dataset: { a: `architecture:${tool}` } });
const editing = () => canEdit() && S.screen === 'plan';
register.shortcuts({ id: 'trim', label: LABELS.trim, keys: ['TR'], run: start('trim'), when: editing });
register.shortcuts({ id: 'split', label: LABELS.split, keys: ['SL'], run: start('split'), when: editing });
