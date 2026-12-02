// Feeder: the level the page is editing, for the 3D view's store (piece A116).
//
// What it feeds. Every element the page holds in `C.elements` (the level the plan shows, in the
// plan's box, as the page has always drawn it in 3D), each placed where it sits (a hosted door on
// its wall: `placementOf`) and at its height above the project's zero, except rooms, which have no
// body to draw. It hands them to the store, which works out what differs from what it holds, so a
// moved wall writes one slot and an element that is gone is dropped. It is asked once per frame the
// 3D view is shown and something changed; while the view is hidden it is not asked at all. It owns
// its elements under the name `level` and wins over the other feeder, which draws the rest of the
// model (feeders/model.js, owner `model`) and puts an element of this level again when it leaves it.
//
// Depends on: the page's state (`C.elements`), `placementOf`, `late` (`seatFamilies`, `isRoom`),
// heights.js (how high each element stands), and the registry's `feeders3d` kind. It registers
// itself when it loads (core/view3d/index.js lists it).

import { late } from '../../late.js';
import { register } from '../../registry.js';
import { C } from '../../state.js';
import { placementOf } from '../../shapes.js';
import { elevationMm } from '../heights.js';

const OWNER = 'level';

/**
 * The pieces of the level being edited, each with the place it sits at now, at its height above the
 * project's zero (core/view3d/heights.js), so it stands where the model feeder draws the rest of its
 * level. While the levels have not come, none is given: an element is not drawn at the ground and
 * then moved; the levels ask the view for another frame when they arrive.
 */
function levelPieces() {
  late.seatFamilies();
  const placed = [];
  for (const piece of C.elements.values()) {
    if (late.isRoom(piece.el)) continue;
    const height = elevationMm(piece.el);
    if (height === null) continue;
    const { x, y, z } = placementOf(piece.el);
    placed.push({ ...piece, el: { ...piece.el, placement: { x, y, z: z + height } } });
  }
  return placed;
}

register.feeders3d({
  id: 'level',
  order: 10,
  feed: (store) => store.sync(levelPieces(), OWNER),
  forget: (store) => store.clear(OWNER),
});
