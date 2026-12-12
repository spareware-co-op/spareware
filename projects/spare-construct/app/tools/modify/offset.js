// Tool: Offset (plan job 25.6, piece A211). Type the distance, then click a wall, a grid line, a
// reference plane or a detail line on the side to offset it to: it moves square to its line by the
// distance, or with Copy (on at first) a copy of it goes there and it stays. `modify.offset`, one
// undo step for each click; the tool stays on for the next. A wall is offset from its centre line,
// so a click on either half of it chooses that side. Works on what is under the pointer, not on
// the selection.
//
// Tab (piece A214) turns the chain on and off: while it is on, a click on a wall offsets the chain
// of walls joined to it end to end, all to the side clicked of that wall, `modify.offset` with
// `chain: true`. Where two walls met, their moved lines meet; what a wall hosts keeps its place
// along it. The chain is followed through the server's joins (`filled`'s `joins.with`) from end
// to end only: a wall joined at its middle (a T) is not in it, and the chain stops where more
// than two walls meet at an end. A curved wall in the chain is sent with it, and the server
// refuses it in words (it is not offset as a concentric arc yet). The chain is followed only once
// every wall's filling this page holds is the server's latest: just after walls are drawn, a wall
// may still hold the filling it had before its neighbours joined it, and the chain would stop there.
//
// Not here yet: the graphical way (the distance from two picked points).

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { ARC, LAYERED, STEPS_PER_MM, steps } from '../../core/shapes.js';
import { hint } from '../../core/plan.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { LABELS, V, copyKey, describe, field, hintOf, lengthOf, modifyRibbon } from './common.js';
import { lineAt, typedLine, typedPoint } from './lines.js';

describe('offset', 'offset', 'an offset');

/** Where the server's refusal shows, as for every Modify tool. */
const WHERE = 'modify';

async function place(at, event) {
  if (!canEdit()) return;
  const distance = lengthOf(V.offsetDistance);
  if (distance === null || distance <= 0) {
    say('Type the distance to offset by, above zero: 1000 mm or 1.2 m.');
    return;
  }
  // A wall's centre line: a click on either half of the wall offsets it to that side.
  const picked = lineAt(event, at, { only: ['centre', 'line'] });
  if (picked.why) {
    say(picked.why);
    return;
  }
  if (chainOn() && !(await wallsSettled())) {
    say("The walls' joins are still coming from the server, so the chain is not known yet: click again in a moment.");
    return;
  }
  const chain = chainOn() ? chainOf(picked.id) : null;
  const elements = chain ? [picked.id, ...chain.filter((id) => id !== picked.id)] : [picked.id];
  // A chain is offset from each wall's own line: the server is given none.
  const args = chain
    ? { elements, chain: true, distance: V.offsetDistance, toward: typedPoint(at) }
    : { elements, line: typedLine(picked.points), distance: V.offsetDistance, toward: typedPoint(at) };
  manage('modify.offset', V.offsetCopy ? { ...args, copy: copyKey() } : args, WHERE);
  $('#hint').innerHTML = hint();
}

/** Whether Tab has turned the chain on, held in `S.pend` (which the core clears when the tool changes). */
const chainOn = () => S.tool === 'offset' && S.pend?.offsetChain === true;

/** A wall the server joins: a layered or a curved wall. */
const joinsWalls = (piece) => piece?.el.recipe.op === LAYERED || piece?.el.recipe.op === ARC;

/** A wall's two ends in the model, in grid steps, as its filled record holds them; or null. */
function endsOf(piece) {
  const args = piece?.fill?.recipe?.args;
  if (!args?.start || !args?.end) return null;
  const { x, y } = piece.el.placement;
  const [ox, oy] = [Math.round(x * STEPS_PER_MM), Math.round(y * STEPS_PER_MM)];
  return [args.start, args.end].map(([px, py]) => [ox + steps(px), oy + steps(py)]);
}

const same = (a, b) => a[0] === b[0] && a[1] === b[1];

/** How long a click with the chain on waits for the walls' fillings to come, in ms. */
const SETTLE_MS = 15000;

/** Whether every wall this page holds has the server's latest filling (none asked again and not yet
 *  back) and no entry of the model is still being applied (a wall drawn and not yet loaded). */
const wallsNow = () =>
  ![...C.elements.values()].some((piece) => joinsWalls(piece) && (piece.stale || piece.filling)) && !C.applying.get(C.model?.id)?.size;

/** Waits until `wallsNow`, at most SETTLE_MS: whether it came. */
async function wallsSettled() {
  const until = performance.now() + SETTLE_MS;
  while (!wallsNow()) {
    if (performance.now() > until) return false;
    await new Promise((done) => setTimeout(done, 50));
  }
  return true;
}

/**
 * The walls joined to `id` end to end, itself first among them, when there is more than itself:
 * from each of its ends, the one wall the server joins to it whose end is there, and on from that
 * wall's other end, until the chain closes, comes to a free end, or comes to an end where more
 * than two walls meet. A wall joined at its middle (a T) is never in it.
 */
function chainOf(id) {
  const chain = [id];
  for (const from of endsOf(C.elements.get(id)) ?? []) {
    let [wall, at] = [id, from];
    for (;;) {
      const here = (C.elements.get(wall)?.fill?.recipe?.args?.joins?.with ?? []).filter((other) => {
        const piece = C.elements.get(other);
        return joinsWalls(piece) && (endsOf(piece) ?? []).some((p) => same(p, at));
      });
      if (here.length !== 1 || chain.includes(here[0])) break;
      [wall] = here;
      chain.push(wall);
      at = endsOf(C.elements.get(wall)).find((p) => !same(p, at));
      if (!at) break;
    }
  }
  return chain.length > 1 ? chain : null;
}

// Tab over the plan while Offset is on, and no control has the keyboard: the chain on or off.
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Tab' || event.ctrlKey || event.altKey || event.metaKey || S.tool !== 'offset') return;
  const free = event.target === document.body || event.target === document.documentElement || event.target.closest?.('#pv-canvas');
  if (S.screen !== 'plan' || !free) return;
  event.preventDefault();
  S.pend = chainOn() ? null : { offsetChain: true };
  $('#hint').innerHTML = hint();
});

hintOf('offset', () =>
  chainOn()
    ? '<b>Offset:</b> click a wall on the side to offset its chain of joined walls to. Tab for one wall or line; Esc to stop.'
    : '<b>Offset:</b> click a wall or a line on the side to offset it to. Tab for a chain of joined walls; Esc to stop.',
);

/** Its panel: the distance and Copy, and the server's refusal. */
function offsetPanel() {
  if (S.tool !== 'offset' || !canEdit()) return undefined;
  const copy = prow(
    'Copy',
    `<input type="checkbox" data-chg="stackmodify" data-modify-field="offsetCopy" data-key="modify-offsetCopy"${V.offsetCopy ? ' checked' : ''} aria-label="Copy">`,
  );
  const rows = field('offsetDistance', 'Offset', 'The distance to offset by') + copy;
  return `${typeSel('offset', 'Modify', `<b>${LABELS.offset}</b>`)}<table class="props" data-modify-tool="offset">${rows}</table>${problem(WHERE)}`;
}

register.tools({ id: 'offset', discipline: 'architecture', order: 200, place, commands: ['modify.offset'] });
register.ribbons({ id: 'offset', order: 1160, ribbon: (config) => modifyRibbon(config, 'offset') });
register.palettes({ id: 'offset', order: 260, palette: offsetPanel });
