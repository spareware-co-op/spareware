// Feeder: the level the page is editing, for the 3D view's store (piece A116).
//
// What it feeds. Every element the page holds in `C.elements` (the level the plan shows, in the
// plan's box, as the page has always drawn it in 3D), each placed where it sits (a hosted door on
// its wall: `placementOf`), except rooms, which have no body to draw. It hands them to the store,
// which works out what differs from what it holds, so a moved wall writes one slot and an element
// that is gone is dropped. It is asked once per frame the 3D view is shown and something changed;
// while the view is hidden it is not asked at all.
//
// Depends on: the page's state (`C.elements`), `placementOf`, `late` (`seatFamilies`, `isRoom`),
// and the registry's `feeders3d` kind. It registers itself when it loads (core/view3d/index.js
// lists it). Another feeder (the rest of the model, by cell) is its own file beside this one and
// feeds under its own owner name; this one's is `level`.

import { late } from '../../late.js';
import { register } from '../../registry.js';
import { C } from '../../state.js';
import { placementOf } from '../../shapes.js';

const OWNER = 'level';

/** The pieces of the level being edited, each with the place it sits at now. */
function levelPieces() {
  late.seatFamilies();
  const placed = [];
  for (const piece of C.elements.values()) {
    if (late.isRoom(piece.el)) continue;
    placed.push({ ...piece, el: { ...piece.el, placement: placementOf(piece.el) } });
  }
  return placed;
}

register.feeders3d({
  id: 'level',
  order: 10,
  feed: (store) => store.sync(levelPieces(), OWNER),
  forget: (store) => store.clear(OWNER),
});
