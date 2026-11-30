// The 3D view's model: what three.js draws for the elements, and nothing else. connect.js owns the
// page, the camera and the lights; this module turns elements into meshes, so that putting the
// renderer of note A04 in three.js's place changes this file and connect.js's one call to it.
//
// This file is the seam, and it stays thin: `elementMeshes(THREE, paints, partPaint)` gives a group
// to add to the scene and `update(pieces)`, which draws exactly the pieces it is given. What is
// held on the graphics card, and the rule that only what changed is written, is the scene store
// (core/view3d/store.js, piece A116): one batched mesh per paint, one item for an element and each
// paint its parts use (piece A117; the triangles are sent as core/view3d/mesh.js says), elements
// whose shapes have the same body sharing one geometry and differing only by their placement, as
// the core's instances do (CON-A8-F4-P5, piece A20). The `store` is returned too, for a feeder that
// puts one element at a time and for the counts (core/view3d/measure.js).

import { createStore } from './core/view3d/store.js';

/**
 * Makes the view's model.
 *
 * @param {object} THREE the three.js module.
 * @param {Record<string, object>} paints a material per element kind, with `other` for the rest.
 * @param {(material: string) => object | null} [partPaint] the paint of a part made of `material`,
 *   or null to draw it in its element's kind's paint.
 * @returns {{group: object, store: object, update: (pieces: Iterable<object>) => void}} the group to
 *   add to the scene, the store behind it, and `update`, which draws every piece that has a shape
 *   and drops what is no longer among them, writing only what differs from what is already drawn.
 */
export function elementMeshes(THREE, paints, partPaint = () => null) {
  const store = createStore(THREE, paints, partPaint);
  return {
    group: store.group,
    store,
    update(pieces) {
      store.sync(pieces);
    },
  };
}
