// Tool: Attach Top/Base and Detach Top/Base, in the Modify Wall panel of a chosen wall's tab (job
// 28.4), as the other program's (read in it, 2027, 12 Dec; construct-standard/02-walls.md):
//
// - "Attach Top" is a split button whose list holds Attach Top and Attach Base, its face the one
//   used last. Either asks for what the chosen walls attach to, in the other program's words, and
//   one click on a floor, a ceiling or a roof attaches each chosen wall's top (or base) to it: `wall.attach`,
//   one entry a wall. The walls stay chosen.
// - "Detach Top/Base" is a split button whose list holds Detach Top/Base and Detach All. Detach
//   Top/Base asks for what to detach from, and one click detaches each chosen wall from it at
//   whichever end (`wall.detach` with `to`); Detach All detaches every chosen wall from everything at
//   once, with no click, and leaves nothing chosen (`wall.detach` alone).
//
// The server refuses in words (a target that is not a floor, a ceiling or a roof, an attachment the wall
// has, a top that would meet its base, in the other program's words); the refusal shows in the
// tool's panel. Esc leaves the tool with the walls still chosen. The server works out the shape.

import { register } from '../../core/registry.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { C, say } from '../../core/state.js';
import { LAYERED } from '../../core/shapes.js';
import { selected } from '../../core/selection.js';
import { paramsFor } from '../../core/parameters.js';
import { readOnlyTable } from './floor.js';

/** Where a refusal of these commands is shown: the tool's panel. */
const WHERE = 'wallattach';
/** The other program's prompts (read in it). */
const ASK_ATTACH = 'Select the roofs, floors, ceilings, toposolid, or parallel walls to which the selected walls should be attached.';
const ASK_DETACH = 'Select the roofs, floors, ceilings, toposolid, or walls from which the selected walls should be detached.';
const WORDS = { top: 'Attach Top', base: 'Attach Base', detach: 'Detach Top/Base' };

/** The Attach split button's face: the one used last. */
let face = 'top';
/** While the tool is in use: what it does (`top`, `base` or `detach`) and the walls it works on. */
let doing = null;

const isWall = (id) => C.elements.get(id)?.el.recipe.op === LAYERED;
/** The chosen layered walls. */
const chosenWalls = () => selected().filter(isWall);

/** Starts Attach Top, Attach Base or Detach Top/Base on the chosen walls. */
function start(mode) {
  const walls = chosenWalls();
  if (!walls.length) {
    say('Choose the walls first.');
    return;
  }
  if (mode !== 'detach') face = mode;
  C.problems.delete(WHERE);
  doing = { mode, walls };
  // In the view the person is in, as the other program's: no move to another view, and a second
  // press while one is in use takes the other choice.
  S.tool = 'wallattach';
  S.pend = null;
  refresh();
}

/** The element id a press landed on, at its own point, or null. */
function underPress(event) {
  const hit = document.elementFromPoint(event.clientX, event.clientY) || event.target;
  return hit?.closest?.('[data-id]')?.dataset.id ?? null;
}

/** A click while the tool is in use: the element picked is attached to, or detached from. */
function place(_at, event) {
  if (!doing) return;
  const id = underPress(event);
  if (!id || doing.walls.includes(id)) {
    say(doing.mode === 'detach' ? ASK_DETACH : ASK_ATTACH);
    return;
  }
  const { mode, walls } = doing;
  walls.forEach((wall, at) => {
    const args = mode === 'detach' ? { element: wall, to: id } : { element: wall, attach: mode, to: id };
    // The tool ends with the last wall's answer, the walls still chosen.
    manage(mode === 'detach' ? 'wall.detach' : 'wall.attach', args, WHERE, at === walls.length - 1 ? leave : undefined);
  });
}

/** Ends the tool, as Esc does: back to selecting, the walls still chosen. */
function leave() {
  doing = null;
  if (S.tool === 'wallattach') ACT.seltool();
}

ACT.stackwallattach = (button) => start(button.dataset.a === 'base' ? 'base' : 'top');
ACT.stackwalldetach = () => start('detach');
/** Detach All: every chosen wall detached from everything, at once; nothing is left chosen. */
ACT.stackwalldetachall = () => {
  const walls = chosenWalls();
  if (!walls.length) {
    say('Choose the walls first.');
    return;
  }
  C.problems.delete(WHERE);
  for (const wall of walls) manage('wall.detach', { element: wall }, WHERE);
  ACT.deselect();
};

/** The Modify Wall panel on the chosen walls' tab, beside the tab's own. */
function ribbon(config) {
  // While Attach or Detach is in use the chosen walls' tab stays, as the other program's does: no tab of the tool's own.
  if (S.tool === 'wallattach') config.contextual = (config.contextual ?? []).filter((one) => one.id !== 'tool');
  if (!canEdit() || S.screen !== 'plan' || !chosenWalls().length) return;
  const tab = config.contextual?.find((one) => one.id === 'sel');
  if (!tab) return;
  const using = S.tool === 'wallattach' ? doing?.mode : null;
  const attach = (mode) => ({ label: WORDS[mode], icon: 'wall', act: 'stackwallattach', a: mode, pressed: using === mode });
  tab.panels.push({
    label: 'Modify Wall',
    items: [
      { ...attach(face), split: true, tip: 'Attach the chosen walls’ top or base to a floor, a ceiling or a roof.', menu: [attach('top'), attach('base')] },
      {
        label: 'Detach Top/Base',
        icon: 'wall',
        act: 'stackwalldetach',
        split: true,
        pressed: using === 'detach',
        tip: 'Detach the chosen walls from an element they are attached to, or from all.',
        menu: [
          { label: 'Detach Top/Base', icon: 'wall', act: 'stackwalldetach' },
          { label: 'Detach All', icon: 'wall', act: 'stackwalldetachall' },
        ],
      },
    ],
  });
}

/** The tool's panel while in use: what it does, to how many walls, and the server's refusal. */
function palette() {
  if (S.tool !== 'wallattach' || !doing) return undefined;
  const count = doing.walls.length;
  return (
    typeSel('wall', 'Modify', `<b>${esc(WORDS[doing.mode])}</b>`) +
    `<table class="props" data-wall-attach="${doing.mode}">${prow('Walls', `${count} chosen`)}</table>` +
    problem(WHERE)
  );
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'wallattach', discipline: 'architecture', order: 15, place, commands: ['wall.attach', 'wall.detach'] });
register.ribbons({ id: 'wallattach', order: 1005, ribbon });
register.hints({
  id: 'wallattach',
  order: 75,
  hint: () => (S.tool === 'wallattach' && doing ? `<b>${esc(WORDS[doing.mode])}:</b> ${esc(doing.mode === 'detach' ? ASK_DETACH : ASK_ATTACH)}` : undefined),
});
register.palettes({ id: 'wallattach', order: 61, palette });
// A chosen wall's worked-out rows, read only, as the other program's palette has them greyed: Top
// and Base is Attached, and its length, area and volume, as the server gives them.
register.properties({
  id: 'wallattach',
  order: 65,
  properties: (piece) => {
    if (piece.el.recipe.op !== LAYERED) return undefined;
    const view = paramsFor(piece);
    return view ? readOnlyTable(view) || undefined : undefined;
  },
});
