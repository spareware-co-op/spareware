// The 3D view's cell blocks: where in the model each slot the store holds lies, in blocks of the
// server's 5 m cells, and which blocks the camera cannot see (piece A128, plan job 15.5).
//
// What it is. The store (store.js) tells it each slot it writes (`place`, with the slot's box) and
// each it lets go (`leave`, `forget`); it keeps them in blocks of 40 m a side (8 by 8 of the server's
// 5 m cells, and 40 m high), a slot in the block that holds the middle of its box, and each block's
// box around its slots. `cull(camera, group)` tests each block's box against what the camera sees
// and leaves out of the draw every slot of a block that lies wholly outside it, by the batched mesh's
// own switch (`setVisibleAt`); the library then never looks at those items: each frame it walks its
// items, and a hidden one is passed over before its ball is tested against the camera or sorted.
//
// What it promises. The same picture, pixel for pixel. A block is left out only when its box, made
// a metre larger all round, lies wholly outside one of the camera's six planes, so nothing of it could
// have been drawn (a metre is far more than the card's rounding at any distance the view reaches).
// The batches, their items and the order they are drawn in do not change: an item left out is only
// missing from the list the library makes, and that list is sorted by a stable sort, so the others
// keep their order, and where two faces lie at one depth the same one shows. A slot placed or moved
// since the last cull is drawn until the next one decides (the next frame's), so a picture drawn
// without a cull can only show more, never less. `cull(null)` draws every block again.
//
// Why blocks hide items and are not batches of their own (the design note, view3d decision 6.4, had a
// batch for each block and paint). A batch for each block multiplies the draw calls (blocks in view
// times paints: hundreds for the whole of a large model, each with script of its own every frame), and
// changes the order items are drawn in, which changes which of two faces at one depth shows. Hiding
// items keeps one batch for each paint, the calls and the order.
//
// Depends on: three.js (handed in: `Frustum`, `Box3`, `Matrix4`), the batched mesh's `setVisibleAt`
// and `getVisibleAt`. Nothing of the page. Used by store.js; asked each frame by steps/cells.js.

const BLOCK = 40000; // mm a side: 8 of the server's 5 m cells, and as high (the design note's measure, decision 6.4)
const MARGIN = 1000; // mm a block's box is made larger by before it is tested, beyond any rounding of the card's

/**
 * Makes the blocks of one store.
 *
 * @param {object} THREE the three.js module.
 * @param {number} [size] a block's side in mm (the default is 40 m).
 */
export function createBlocks(THREE, size = BLOCK) {
  // key -> { key, slots: Set<slot>, box: Box3 (the group's own coordinates), loose, hidden, stale }:
  // `loose` when a slot left or moved, so its box is made again from its slots before the next test;
  // `stale` when a slot was placed in it since the last cull, so that cull sets every slot again.
  const blocks = new Map();
  // a batched mesh -> (instance -> slot), slot = { mesh, instance, block, low: [x, y, z], high: [x, y, z], hidden }
  const where = new Map();
  const frustum = new THREE.Frustum();
  const seen = new THREE.Matrix4();
  const padded = new THREE.Box3();
  const point = new THREE.Vector3();
  let culls = 0;

  const keyOf = (box, offset) =>
    [
      Math.floor(((box.min.x + box.max.x) / 2 + offset.x) / size),
      Math.floor(((box.min.y + box.max.y) / 2 + offset.y) / size),
      Math.floor(((box.min.z + box.max.z) / 2 + offset.z) / size),
    ].join(',');

  function show(slot, drawn) {
    if (slot.hidden === !drawn) return;
    slot.mesh.setVisibleAt(slot.instance, drawn);
    slot.hidden = !drawn;
  }

  function takeOut(slot) {
    const { block } = slot;
    block.slots.delete(slot);
    if (block.slots.size === 0) blocks.delete(block.key);
    else block.loose = true;
  }

  function reshape(block) {
    block.box.makeEmpty();
    for (const { low, high } of block.slots) {
      block.box.expandByPoint(point.set(low[0], low[1], low[2]));
      block.box.expandByPoint(point.set(high[0], high[1], high[2]));
    }
    block.loose = false;
  }

  return {
    /**
     * Slot `instance` of `mesh` is where `box` says (three.js's axes, the group's own coordinates;
     * `offset` is the group's position, so a block is the same wherever the store's origin is). It is
     * drawn until the next cull.
     */
    place(mesh, instance, box, offset) {
      if (!where.has(mesh)) where.set(mesh, new Map());
      const mine = where.get(mesh);
      const key = keyOf(box, offset);
      let slot = mine.get(instance);
      if (slot && slot.block.key !== key) {
        takeOut(slot);
        slot.block = null;
      }
      if (!slot) {
        slot = { mesh, instance, block: null, low: [0, 0, 0], high: [0, 0, 0], hidden: false };
        mine.set(instance, slot);
      } else if (slot.block) {
        slot.block.loose = true; // it moved within its block, which may now reach less far
      }
      slot.low = [box.min.x, box.min.y, box.min.z];
      slot.high = [box.max.x, box.max.y, box.max.z];
      if (!slot.block) {
        let block = blocks.get(key);
        if (!block) {
          block = { key, slots: new Set(), box: new THREE.Box3(), loose: false, hidden: false, stale: false };
          blocks.set(key, block);
        }
        block.slots.add(slot);
        slot.block = block;
      }
      slot.block.box.union(box);
      slot.block.stale = true;
      show(slot, true);
    },

    /** Slot `instance` of `mesh` is let go (the store deletes it next). */
    leave(mesh, instance) {
      const mine = where.get(mesh);
      const slot = mine?.get(instance);
      if (!slot) return;
      takeOut(slot);
      mine.delete(instance);
    },

    /** Every slot of `mesh` is let go: its batch is disposed of. */
    forget(mesh) {
      const mine = where.get(mesh);
      if (!mine) return;
      for (const slot of mine.values()) takeOut(slot);
      where.delete(mesh);
    },

    /**
     * Leaves out of the draw every block wholly outside what `camera` sees and draws every other,
     * for the group (`group`, the store's) as it is placed now. With no camera, every block is drawn.
     * Only the slots of a block that changed sides, or had a slot placed in it, are looked at: with the
     * camera still and nothing written, a cull tests the blocks and touches no slot.
     *
     * @returns {{ tested: number, hidden: number, changed: number, walked: number, reshaped: number }}
     *   the blocks tested, how many of them are left out, how many slots were switched, how many slots
     *   were looked at, and how many blocks had their box made again (a slot left or moved).
     */
    cull(camera, group) {
      culls += 1;
      if (camera) {
        camera.updateMatrixWorld();
        group.updateMatrixWorld();
        seen.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(group.matrixWorld);
        frustum.setFromProjectionMatrix(seen, camera.coordinateSystem);
      }
      let hidden = 0;
      let changed = 0;
      let walked = 0;
      let reshaped = 0;
      for (const block of blocks.values()) {
        if (block.loose) {
          reshape(block);
          reshaped += 1;
        }
        const out = Boolean(camera) && !frustum.intersectsBox(padded.copy(block.box).expandByScalar(MARGIN));
        if (out) hidden += 1;
        if (out === block.hidden && !block.stale) continue;
        walked += block.slots.size;
        for (const slot of block.slots) {
          if (slot.hidden !== out) changed += 1;
          show(slot, !out);
        }
        block.hidden = out;
        block.stale = false;
      }
      return { tested: blocks.size, hidden, changed, walked, reshaped };
    },

    /**
     * Plain figures: a block's side in mm, how many blocks there are and how many are left out, the
     * slots they hold and how many of those are left out, and how often it culled.
     */
    inspect() {
      let hidden = 0;
      let slots = 0;
      let slotsHidden = 0;
      for (const block of blocks.values()) {
        if (block.hidden) hidden += 1;
        slots += block.slots.size;
        for (const slot of block.slots) if (slot.hidden) slotsHidden += 1;
      }
      return { size, blocks: blocks.size, hidden, slots, slots_hidden: slotsHidden, culls };
    },

    /** The block slot `instance` of `mesh` is in, as its key ("x,y,z" counted in blocks, three.js's axes), or null. */
    blockOf: (mesh, instance) => where.get(mesh)?.get(instance)?.block.key ?? null,
  };
}
