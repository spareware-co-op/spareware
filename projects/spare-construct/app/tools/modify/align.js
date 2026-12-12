// Tool: Align (plan job 25.6, piece A211). Pick the reference line (a wall's face or centre, a grid
// line, a reference plane, a detail line), then a line of the element to move onto it, parallel to
// it: the element moves square to the reference, what it hosts with it. `modify.align`, one undo
// step for each element lined up. With Multiple alignment the reference is kept for the next
// element; otherwise the next click picks a new reference. Esc lets go of a reference, then ends
// the tool. Works on what is under the pointer, not on the selection. A wall's end face picked
// square to the reference moves that end alone, the wall growing or shrinking (piece A212).
//
// Prefer: which of a wall's lines along it a click anywhere on the wall takes: its centre line (the
// default), its nearer finish face, its core's centre line or its nearer core face (lines.js).

import { register } from '../../core/registry.js';
import { say } from '../../core/state.js';
import { hint, queueDraw } from '../../core/plan.js';
import { STEPS_PER_MM } from '../../core/shapes.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { LABELS, V, choose_, describe, hintOf, modifyRibbon } from './common.js';
import { lineAt, typedLine } from './lines.js';

describe('align', 'aligned', 'an align');

/** Where the server's refusal shows, as for every Modify tool. */
const WHERE = 'modify';

/** The reference picked, `{ id, points }`, held in `S.pend` (which the core clears when the tool changes). */
const referenceOf = () => (S.tool === 'align' && S.pend?.align) || null;

function place(at, event) {
  if (!canEdit()) return;
  const reference = referenceOf();
  if (!reference) {
    const picked = lineAt(event, at, { prefer: V.prefer });
    if (picked.why) {
      say(picked.why);
      return;
    }
    S.pend = { align: picked };
    $('#hint').innerHTML = hint();
    return;
  }
  const picked = lineAt(event, at, { prefer: V.prefer, along: reference.points });
  if (picked.why) {
    // Nothing moves, and the tool goes back to its first pick, as the other program does; the
    // reason is said in words, as every refusal here is.
    say(picked.why);
    S.pend = null;
    $('#hint').innerHTML = hint();
    return;
  }
  if (picked.id === reference.id) {
    say('Pick a line of another element to bring onto the reference.');
    return;
  }
  // A wall's end face, picked square to the reference: that end alone moves (piece A212).
  const args =
    picked.what === 'end'
      ? { elements: [picked.id], reference: typedLine(reference.points), end: picked.end === 0 ? 'start' : 'end' }
      : { elements: [picked.id], reference: typedLine(reference.points), line: typedLine(picked.points) };
  manage('modify.align', args, WHERE);
  // Multiple alignment, or Ctrl with the click, keeps the reference for the next.
  if (!V.multipleAlign && !event.ctrlKey && !event.metaKey) S.pend = null;
  $('#hint').innerHTML = hint();
}

// Esc lets go of the reference first; a second Esc ends the tool, as the core's Esc does.
document.addEventListener(
  'keydown',
  (event) => {
    if (event.key !== 'Escape' || !referenceOf()) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    S.pend = null;
    $('#hint').innerHTML = hint();
    // The reference's dashed line goes with it.
    queueDraw();
  },
  true,
);

hintOf('align', () =>
  referenceOf()
    ? '<b>Align:</b> click the line to bring onto the reference. Esc to pick another reference.'
    : '<b>Align:</b> click the reference line: a wall face or centre, a grid line, a reference plane or a detail line.',
);

/** Its panel: Multiple alignment and Prefer, and the server's refusal. */
function alignPanel() {
  if (S.tool !== 'align' || !canEdit()) return undefined;
  const multiple = prow(
    'Multiple alignment',
    `<input type="checkbox" data-chg="stackmodify" data-modify-field="multipleAlign" data-key="modify-multipleAlign"${V.multipleAlign ? ' checked' : ''} aria-label="Multiple alignment">`,
  );
  const prefer = choose_('prefer', 'Prefer', [
    ['centres', 'Wall centres'],
    ['faces', 'Wall faces'],
    ['core-centres', 'Core centres'],
    ['core-faces', 'Core faces'],
  ]);
  const picked = prow('Reference', referenceOf() ? '<span data-align-reference>picked</span>' : '<span class="faint">None yet: click one</span>');
  return `${typeSel('align', 'Modify', `<b>${LABELS.align}</b>`)}<table class="props" data-modify-tool="align">${picked}${multiple}${prefer}</table>${problem(WHERE)}`;
}

/** The reference picked, drawn dashed over the plan until it is let go of. */
function referenceSvg() {
  const reference = referenceOf();
  if (!reference) return '';
  const [[ax, ay], [bx, by]] = reference.points.map((p) => p.map((v) => v / STEPS_PER_MM));
  // Drawn over what it was picked from, it takes no clicks: a click there is on the line beneath.
  return `<line class="ln ap dd" data-align-reference-line pointer-events="none" x1="${ax}" y1="${ay}" x2="${bx}" y2="${by}"/>`;
}

register.tools({ id: 'align', discipline: 'architecture', order: 190, place, commands: ['modify.align'] });
register.ribbons({ id: 'align', order: 1150, ribbon: (config) => modifyRibbon(config, 'align') });
register.palettes({ id: 'align', order: 250, palette: alignPanel });
register.layers({ id: 'align-reference', order: 960, over: referenceSvg });
