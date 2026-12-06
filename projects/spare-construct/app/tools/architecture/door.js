// Tool: the door tool.

import { late } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { edit } from '../../core/channel.js';
import { recipe } from '../../core/plan.js';
import { typedMm } from '../../core/placement.js';
import { canEdit } from '../../core/problems.js';
import { onWall } from './wall.js';

// The tool's choice, kept as typed: how high above its wall's base a door stands (its `up`).
C.doorTool = { up: '0 mm' };

/** The door tool's options: the height above the wall's base its doors stand at. */
function doorToolHtml() {
  let html = '<span class="lbl">New door</span><table class="props">';
  html += prow("Height above the wall's base", `<input class="inp" data-chg="stackdoortoolup" data-key="door-tool-up" value="${esc(C.doorTool.up)}" aria-label="Height above the wall's base">`);
  return `${html}</table><p class="pad small muted">Click on a wall. The side you click is the side it goes on.</p>`;
}

CHG.stackdoortoolup = (input) => {
  C.doorTool.up = input.value;
};

/** How wide the door tool's doors are, in millimetres. */
const DOOR_WIDTH = 900;

function placeDoor(at) {
  const wall = late.wallAt(at);
  if (!wall) {
    say('Click on a wall to place a door.');
    return;
  }
  const width = DOOR_WIDTH;
  // A door is hosted on a face of the wall, by the name the geometry gave it, not on the wall:
  // the side clicked, as far along the wall from its start as the click, less half the door, as
  // thick as the wall.
  const spot = onWall(wall, at, width);
  const face = spot && wall.shape.names.find((name) => name.role === (spot.exterior ? 'exterior' : 'interior'));
  if (!face) {
    say('That wall has no side to place a door on.');
    return;
  }
  const { offset, thickness } = spot;
  const args = { width, thickness, height: 2100, axis: spot.axis };
  edit('hosted.place', {
    element: `D-${crypto.randomUUID().slice(0, 8)}`,
    kind: 'door',
    host: wall.el.id,
    face: face.name,
    along: typedMm(offset),
    up: C.doorTool.up.trim() || '0 mm',
    recipe: recipe('door.single', args),
  });
}

/** The door tool, after the wall tool in the Build panel. */
function doorRibbon(config) {
  const build = config.tabs?.find((tab) => tab.id === 'arch')?.panels.find((panel) => panel.label === 'Build');
  if (!build || build.items.some((item) => item.a === 'architecture:door')) return;
  const wall = build.items.findIndex((item) => item.a === 'architecture:wall');
  build.items.splice(wall + 1, 0, DT_('architecture', 'door'));
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'door', discipline: 'architecture', order: 80, place: (at) => placeDoor(at) });
register.placing({ id: 'door', order: 80, hosted: () => (S.tool === 'door' ? DOOR_WIDTH : undefined) });
register.ribbons({ id: 'door', order: 2, ribbon: (config) => doorRibbon(config) });
register.palettes({ id: 'door', order: 65, palette: () => (S.tool === 'door' && canEdit() ? doorToolHtml() : undefined) });
register.hints({ id: 'door', order: 80, hint: () => (S.tool === 'door' ? '<b>Door:</b> click on a wall to place a door.' : undefined) });
