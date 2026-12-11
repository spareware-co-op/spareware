// The 3D view's scene store: what is on the graphics card for the open model's elements, and the
// only thing that writes to it (piece A116, the first of the 3D view's pieces).
//
// What it is. One batched mesh per paint, each with room to grow. An element is held as one slot per
// paint its parts use (a layered wall's layers are its parts, each in its material's paint, and the
// layers of one paint are one slot, piece A117); a slot is one instance of a shape stored once in its
// paint's batch. A shape is keyed as the view always keyed it (the element's body, and for its parts
// which they are, what they are made of and where they lie), with a count of the slots that use it,
// so every door of one type is one shape drawn many times.
//
// What it promises. `put` compares what it is given with what it holds and writes only the
// difference: nothing differs, nothing is written; only the placement differs, one matrix is
// written; the shape differs, the element's slots are made again on the new shape, and the old shape
// is deleted when its count reaches zero. `drop` deletes the element's slots. A batch that fills is
// grown by half again; the gaps deleted shapes leave are packed when they pass a quarter of the
// batch. `last` says what the most recent change wrote, so a test can assert "one wall moved, one
// matrix written" as a count, not a time. The picture is the same as the view drew when it built
// every element again on every change (view3d-check.html compares the pixels).
//
// Owners (piece A118). Each element is held for one `owner`, the feeder that put it last: `sync(pieces, owner)`
// draws exactly an owner's pieces and drops that owner's others, `putMany(pieces, owner)` draws pieces as they
// arrive and drops nothing, `dropMany(ids)` and `clear(owner)` take elements away, and `ownerOf(id)` says who holds
// one, so a feeder can leave out what another holds (the level being edited wins over the rest of the model, which
// puts an element again when the level lets it go). `extent()` is the box the held shapes reach, model mm, z up, for
// fitting the camera and setting its near and far planes (core/viewport3d.js).
//
// What the card is asked for (piece A117). One item per element and paint, not one per part: an
// element's parts that are painted alike are one shape, so a curtain wall of 90 parts in two materials
// is two items. What the triangles are sent as (each corner once with an index, no direction on any
// corner) is chosen in mesh.js, which also says how a paint must be set for that (`prepare`): the store sets it on every paint it makes a batch for, so the paints
// handed in need not be made that way.
//
// The origin. Positions are held relative to the model's middle, and the group is moved back by it,
// so a site far from zero does not jitter in 32-bit numbers. While the model's middle is within a
// kilometre of zero the origin stays at zero (32-bit numbers hold a millimetre's tenth at that
// distance, and a different origin would only change how coplanar faces round against each other,
// so the picture would no longer be the same as before); when it is further, the origin is the
// middle in whole metres, and it is taken again if the model's middle ends up over a kilometre from
// the origin it has. A shape built in the model's own coordinates (a layered wall or floor, which sits
// at placement zero) has the origin taken off its corners before they become 32-bit numbers; a shape
// built at its own zero has it taken off its placement. Which is which is read from the shape's box:
// over 100 m from its own zero is "in the model's own coordinates".
//
// What the camera cannot see (piece A128). Every slot written is placed in its cell block (blocks.js),
// and `cull(camera)` leaves out of the draw the blocks wholly outside what the camera sees; the view
// asks for it before each frame (steps/cells.js). It changes nothing but which items the library
// looks at: the picture is the same.
//
// Choosing (piece A155, core/view3d/pick.js). `idAt(mesh, instance)` says whose slot an instance is, for a
// ray's hit; `slots(id)` and `triangles(id, visit)` say where an element is, for a box; `tint(colours)`
// draws chosen and lit elements in a colour of their own (the instance's colour is the colour wanted
// over the paint's, so the element shows in that colour however it is painted), kept as slots are made
// again; `tinted()` says which are.
//
// Depends on: mesh.js (the triangles), blocks.js (the cell blocks). Nothing of the page. The three.js
// module, the paints and the part-to-paint rule are handed in (as view3d.js hands them), and the
// elements are handed in by a feeder. Nothing here is rebuilt while the 3D view is hidden: the
// viewport only asks a feeder to feed while it is shown.
//
// The batches are drawn by the library in the order of their paints' ids, not the order they were made in
// (it sorts opaque objects by material id); items in a batch by their distance from the camera, or, with its
// per-frame sort off, in the order of their instance numbers (a freed number is given out again, smallest
// first). Nothing here depends on either order: a face drawn first wins a tie, and which one is arbitrary.
//
// The library's per-frame sort and per-item test are left on (its default): it makes the list of
// what to draw again every frame, so slots may change at any time. Turning the sort off would save
// script each frame but changes which of two faces at one depth shows (piece A128's note says how much).

import { createBlocks } from './blocks.js';
import { cardMesh, prepare } from './mesh.js';

const FAR = 100000; // mm: a shape reaching further than this from its own zero is in the model's own coordinates
const ROUND = 1000; // mm: the origin is a whole number of metres
const RECENTRE = 1000000; // mm: the model's middle may be this far from the origin; further, the origin is taken again
const GROW = 1.5; // a full batch becomes this much bigger
const HEADROOM = 1.25; // a new batch is made this much bigger than what it first holds
const PACK = 0.25; // gaps are packed when they hold more than this part of a batch's corners
const LEAST = { instances: 64, vertices: 4096, indices: 8192 }; // the smallest batch

const blank = () => ({
  elements: 0, dropped: 0, matrices: 0, instancesAdded: 0, instancesRemoved: 0,
  shapesAdded: 0, shapesRemoved: 0, grown: 0, packed: 0, rebuilt: 0, ms: 0,
});

/**
 * Makes a store.
 *
 * @param {object} THREE the three.js module.
 * @param {Record<string, object>} paints a material per element kind, with `other` for the rest.
 * @param {(material: string) => object | null} [partPaint] the paint of a part made of `material`,
 *   or null to draw it in its element's kind's paint.
 */
export function createStore(THREE, paints, partPaint = () => null) {
  const group = new THREE.Group();
  const batches = new Map(); // paint -> its batch
  // element id -> { owner, piece, list, partPaints, x, y, z, low, high, groups: [{ batch, shape, key, paint, parts, instance }] }
  const held = new Map();
  const unused = new Set(); // shapes whose count reached zero in this change, deleted when it ends
  const blocks = createBlocks(THREE); // every slot's cell block, and which blocks the camera cannot see
  const reach = { min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] }; // model mm
  const spot = new THREE.Matrix4();
  const scratch = new THREE.Box3();
  const shift = new THREE.Vector3();
  let origin = null; // { x, y, z } in model mm, or null while nothing is held
  const owners = new Map(); // a batch's mesh -> Map(instance -> element id): whose each slot is
  const tints = new Map(); // element id -> the colour it is drawn in over its paints (chosen, or lit)
  const WHITE = new THREE.Color(1, 1, 1);
  const over = new THREE.Color();
  let last = blank();

  // --- What a piece is made of ---

  const listsOf = new WeakMap(); // a display -> { body, list }: its parts' keys, for the body they were made for
  /**
   * The parts of a display, each with the key that tells it apart (one entry with no part for a shape
   * drawn whole). The same list comes back for the same display and body, so that "the same list" says
   * that nothing about the parts changed.
   */
  function partsOf(body, display) {
    let known = listsOf.get(display);
    if (!known || known.body !== body) {
      const parts = display.parts?.length ? display.parts : [null];
      // One body may be drawn in parts that differ (a layered wall's one box), so a part is told
      // apart by what it is made of and where it lies too.
      known = {
        body,
        list: parts.map((part, n) => ({
          part,
          key: part ? `${n}#${part.material}#${(part.outline ?? []).join(';')}` : '',
        })),
      };
      listsOf.set(display, known);
    }
    return known.list;
  }

  const paintOf = (part, el) => (part && partPaint(part.material)) || paints[el.kind] || paints.other;

  /** Whether every part of `list` has the paint it was held with. */
  function paintedAsHeld(rec, list, el) {
    for (let n = 0; n < list.length; n += 1) {
      if (paintOf(list[n].part, el) !== rec.partPaints[n]) return false;
    }
    return true;
  }

  /** The slots an element needs: its parts painted alike joined into one, each with the key of its shape. */
  function groupsOf(body, list, partPaints) {
    const groups = [];
    const byPaint = new Map();
    list.forEach(({ key }, n) => {
      let slot = byPaint.get(partPaints[n]);
      if (!slot) {
        slot = { paint: partPaints[n], parts: [], keys: [], key: '' };
        byPaint.set(partPaints[n], slot);
        groups.push(slot);
      }
      slot.parts.push(n);
      slot.keys.push(key);
    });
    for (const slot of groups) slot.key = `${body}|${slot.keys.join('|')}`;
    return groups;
  }

  const measured = new WeakMap(); // a mesh -> its box, for a shape that does not come with one
  /** A shape's box in its own coordinates: { min: [x, y, z], max: [x, y, z] } in model mm. */
  function extentOf(shape, display) {
    const b = shape.bounds;
    if (b?.min && b?.max) return b;
    let box = measured.get(display.mesh);
    if (!box) {
      const { positions } = display.mesh;
      box = { min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] };
      for (let i = 0; i < positions.length; i += 3) {
        for (let k = 0; k < 3; k += 1) {
          box.min[k] = Math.min(box.min[k], positions[i + k]);
          box.max[k] = Math.max(box.max[k], positions[i + k]);
        }
      }
      measured.set(display.mesh, box);
    }
    return box;
  }

  const farFrom = ({ min, max }) => Math.max(...min.map(Math.abs), ...max.map(Math.abs)) > FAR;

  // --- Shapes, as the card holds them ---

  /**
   * One slot's shape for the card (mesh.js makes the triangles): the display's `list[n]` parts of
   * `slot.parts` joined, in three.js's axes (model z is up) with the origin taken off when `far`.
   * Returns the geometry, how many corners and indices it has and its box in the batch's own coordinates.
   */
  function shapeFor(display, list, slot, far) {
    const ranges = list[0].part ? slot.parts.map((n) => list[n].part.triangles) : null;
    const made = cardMesh(display.mesh, ranges, far ? [origin.x, origin.y, origin.z] : [0, 0, 0]);
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(made.positions, 3));
    geometry.setIndex(new THREE.BufferAttribute(made.indices, 1));
    const box = new THREE.Box3(new THREE.Vector3(...made.min), new THREE.Vector3(...made.max));
    return { geometry, vertices: made.vertices, indices: made.indices.length, box };
  }

  // --- Batches: one per paint, with room to grow ---

  function batchFor(paint) {
    let batch = batches.get(paint);
    if (!batch) {
      prepare(THREE, paint);
      batch = {
        paint, mesh: null, shapes: new Map(), pending: new Map(), live: 0, used: 0, tail: 0, usedIndices: 0, indexTail: 0,
        roomInstances: 0, roomVertices: 0, roomIndices: 0, box: new THREE.Box3(), touched: false,
      };
      batches.set(paint, batch);
    }
    return batch;
  }

  /** Makes room in a batch for `instances` more slots, `vertices` more corners and `indices` more indices. */
  function reserve(batch, instances, vertices, indices) {
    const slots = batch.live + instances;
    if (!batch.mesh) {
      batch.roomInstances = Math.max(LEAST.instances, Math.ceil(slots * HEADROOM));
      batch.roomVertices = Math.max(LEAST.vertices, Math.ceil(vertices * HEADROOM));
      batch.roomIndices = Math.max(LEAST.indices, Math.ceil(indices * HEADROOM));
      batch.mesh = new THREE.BatchedMesh(batch.roomInstances, batch.roomVertices, batch.roomIndices, batch.paint);
      group.add(batch.mesh);
      return;
    }
    if (slots > batch.roomInstances) {
      batch.roomInstances = Math.max(slots, Math.ceil(batch.roomInstances * GROW));
      batch.mesh.setInstanceCount(batch.roomInstances);
      last.grown += 1;
    }
    const short = () => batch.tail + vertices > batch.roomVertices || batch.indexTail + indices > batch.roomIndices;
    if (short()) {
      if (batch.tail > batch.used || batch.indexTail > batch.usedIndices) pack(batch);
      if (short()) {
        if (batch.tail + vertices > batch.roomVertices) {
          batch.roomVertices = Math.max(batch.tail + vertices, Math.ceil(batch.roomVertices * GROW));
        }
        if (batch.indexTail + indices > batch.roomIndices) {
          batch.roomIndices = Math.max(batch.indexTail + indices, Math.ceil(batch.roomIndices * GROW));
        }
        batch.mesh.setGeometrySize(batch.roomVertices, batch.roomIndices);
        last.grown += 1;
      }
    }
  }

  /** Moves every live shape's corners and indices down over the gaps deleted shapes left. */
  function pack(batch) {
    batch.mesh.optimize();
    batch.tail = batch.used;
    batch.indexTail = batch.usedIndices;
    last.packed += 1;
  }

  function disposeBatch(batch) {
    if (batch.mesh) {
      owners.delete(batch.mesh);
      blocks.forget(batch.mesh);
      group.remove(batch.mesh);
      batch.mesh.dispose();
      batch.mesh = null;
    }
    batch.shapes.clear();
    batches.delete(batch.paint);
  }

  /** Stores a shape that was made ahead in `batch.pending`. */
  function addShape(batch, key) {
    const { geometry, vertices, indices, box } = batch.pending.get(key);
    batch.pending.delete(key);
    const id = batch.mesh.addGeometry(geometry);
    geometry.dispose();
    const range = batch.mesh.getGeometryRangeAt(id);
    batch.tail = range.vertexStart + range.reservedVertexCount;
    batch.indexTail = range.indexStart + range.reservedIndexCount;
    batch.used += vertices;
    batch.usedIndices += indices;
    const shape = { batch, key, id, vertices, indices, box, users: 0 };
    batch.shapes.set(key, shape);
    last.shapesAdded += 1;
    return shape;
  }

  function sweep() {
    for (const shape of unused) {
      const { batch } = shape;
      if (shape.users > 0 || !batch.mesh || batch.shapes.get(shape.key) !== shape) continue;
      batch.mesh.deleteGeometry(shape.id);
      batch.shapes.delete(shape.key);
      batch.used -= shape.vertices;
      batch.usedIndices -= shape.indices;
      last.shapesRemoved += 1;
    }
    unused.clear();
  }

  // --- Slots ---

  /** Where a slot's shape sits in its batch: the placement less the origin, unless the origin is already off the shape's corners. */
  function aim(far, x, y, z) {
    const [ox, oy, oz] = far ? [0, 0, 0] : [origin.x, origin.y, origin.z];
    return [x - ox, z - oz, y - oy]; // model z is three.js's up
  }

  function write(batch, instance, shape, to) {
    batch.mesh.setMatrixAt(instance, spot.makeTranslation(to[0], to[1], to[2]));
    batch.box.union(scratch.copy(shape.box).translate(shift.set(to[0], to[1], to[2])));
    blocks.place(batch.mesh, instance, scratch, group.position);
    batch.touched = true;
    last.matrices += 1;
  }

  function release(slot) {
    owners.get(slot.batch.mesh)?.delete(slot.instance);
    blocks.leave(slot.batch.mesh, slot.instance);
    slot.batch.mesh.deleteInstance(slot.instance);
    slot.batch.live -= 1;
    slot.shape.users -= 1;
    if (slot.shape.users === 0) unused.add(slot.shape);
    last.instancesRemoved += 1;
  }

  /**
   * Draws a slot in `colour` over its paint, or in its paint (null). The instance's colour multiplies
   * the paint's, so it is the colour wanted over the paint's, channel by channel: a slot shows in the
   * same colour whatever it is painted. A new instance is drawn in its paint (the library sets it white).
   */
  function tintSlot(slot, colour) {
    if (!colour) {
      slot.batch.mesh.setColorAt(slot.instance, WHITE);
      return;
    }
    const paint = slot.paint.color ?? WHITE;
    const part = (want, have) => want / Math.max(have, 0.02);
    over.setRGB(part(colour.r, paint.r), part(colour.g, paint.g), part(colour.b, paint.b));
    slot.batch.mesh.setColorAt(slot.instance, over);
  }

  function forget(id) {
    const rec = held.get(id);
    if (!rec) return;
    for (const slot of rec.groups) release(slot);
    held.delete(id);
    last.dropped += 1;
  }

  // --- Changes ---

  /** Runs `work` as one change: afterwards the gaps are tidied, the bounds are right and `last` says what it wrote. */
  function change(work) {
    last = blank();
    const t = performance.now();
    work();
    sweep();
    settle();
    last.ms = performance.now() - t;
  }

  /** Tidies every batch: one with nothing in it is let go, gaps are packed, and its bounds are said. */
  function tidy() {
    for (const batch of [...batches.values()]) {
      if (batch.live === 0) {
        disposeBatch(batch);
        continue;
      }
      if (batch.tail - batch.used > PACK * batch.roomVertices || batch.indexTail - batch.usedIndices > PACK * batch.roomIndices) {
        pack(batch);
      }
      if (batch.touched) {
        batch.touched = false;
        // The library works its bounds out once and keeps them, so a batch that grows says its own.
        batch.mesh.boundingBox = batch.box;
        batch.mesh.boundingSphere = batch.box.getBoundingSphere(new THREE.Sphere());
      }
    }
  }

  const noReach = () => {
    reach.min.fill(Infinity);
    reach.max.fill(-Infinity);
  };

  function settle() {
    tidy();
    if (held.size === 0) {
      origin = null;
      group.position.set(0, 0, 0);
      noReach();
      return;
    }
    if (last.dropped > 0) {
      // What was let go no longer counts towards where the model's middle is.
      noReach();
      for (const { low, high } of held.values()) {
        for (let k = 0; k < 3; k += 1) {
          reach.min[k] = Math.min(reach.min[k], low[k]);
          reach.max[k] = Math.max(reach.max[k], high[k]);
        }
      }
    }
    const middle = reach.min.map((low, k) => (low + reach.max[k]) / 2);
    const away = Math.max(
      Math.abs(middle[0] - origin.x), Math.abs(middle[1] - origin.y), Math.abs(middle[2] - origin.z),
    );
    if (away > RECENTRE) {
      rebuild();
      sweep();
      tidy();
    }
  }

  /** Takes the origin again and writes every element again: a rare change, when the model has moved far. */
  function rebuild() {
    const again = new Map(); // owner -> its pieces
    for (const rec of held.values()) {
      if (!again.has(rec.owner)) again.set(rec.owner, []);
      again.get(rec.owner).push(rec.piece);
    }
    held.clear();
    unused.clear();
    for (const batch of [...batches.values()]) disposeBatch(batch);
    origin = null;
    group.position.set(0, 0, 0);
    noReach();
    for (const [owner, pieces] of again) putAll(pieces, owner);
    last.rebuilt += 1;
  }

  /** Chooses the origin from what is about to be written: zero, or the middle of its box in whole metres when that is far. */
  function centreOn(todo) {
    const low = [Infinity, Infinity, Infinity];
    const high = [-Infinity, -Infinity, -Infinity];
    for (const { piece, display, at } of todo) {
      const { min, max } = extentOf(piece.shape, display);
      const place = [at.x, at.y, at.z];
      for (let k = 0; k < 3; k += 1) {
        low[k] = Math.min(low[k], place[k] + min[k]);
        high[k] = Math.max(high[k], place[k] + max[k]);
      }
    }
    const middle = low.map((l, k) => (l + high[k]) / 2);
    // Within a kilometre of zero the origin stays there: nothing to gain, and the picture stays as it was.
    const [x, y, z] = Math.max(...middle.map(Math.abs)) <= RECENTRE ? [0, 0, 0] : middle.map((m) => Math.round(m / ROUND) * ROUND);
    origin = { x, y, z };
    group.position.set(x, z, y);
    group.updateMatrixWorld(true);
  }

  /** Writes the difference between `pieces` (all of `owner`) and what is held. */
  function putAll(pieces, owner) {
    // What has to be written: { id, piece, owner, display, list, partPaints, slots, reuse, at, rec, far }, where
    // `slots` are the slots the element needs (parts painted alike joined) and `reuse[n]` is the number of
    // the slot held for slot n when that one is held as it should be (same shape, same paint), or -1; then
    // only its place is checked.
    const todo = [];
    for (const piece of pieces) {
      const id = piece.el.id;
      const rec = held.get(id);
      const display = piece.shape?.displays?.[0];
      if (!display?.mesh) {
        forget(id); // nothing to draw
        continue;
      }
      const list = partsOf(piece.shape.body, display);
      const { x, y, z } = piece.el.placement;
      const here = rec && rec.x === x && rec.y === y && rec.z === z;
      let partPaints = null;
      let slots = null;
      let reuse = null;
      if (rec && rec.list === list && paintedAsHeld(rec, list, piece.el)) {
        // The usual case first, with nothing made: held as it should be.
        rec.piece = piece;
        rec.owner = owner;
        if (here) continue; // nothing differs: nothing is written
        partPaints = rec.partPaints;
        slots = rec.groups;
        reuse = slots.map((_, n) => n);
      } else {
        partPaints = list.map(({ part }) => paintOf(part, piece.el));
        slots = groupsOf(piece.shape.body, list, partPaints);
        reuse = slots.map((slot) => (rec ? rec.groups.findIndex((have) => have.paint === slot.paint && have.key === slot.key) : -1));
        if (rec && slots.length === rec.groups.length && reuse.every((n) => n >= 0)) {
          // The same shapes in the same paints (a shape handed in again as a new object): nothing to make.
          rec.piece = piece;
          rec.owner = owner;
          rec.list = list;
          rec.partPaints = partPaints;
          if (here) continue;
        }
      }
      todo.push({ id, piece, owner, display, list, partPaints, slots, reuse, at: { x, y, z }, rec });
    }
    if (todo.length === 0) return;
    if (origin === null) centreOn(todo);

    // A slot that is not held as it should be is made again on its new shape; the old ones go
    // first, so their room is used.
    for (const { rec, reuse } of todo) {
      if (!rec) continue;
      const kept = new Set(reuse);
      rec.groups.forEach((slot, n) => {
        if (!kept.has(n)) release(slot);
      });
    }

    // Shapes the batches do not hold are made ahead, so each batch is grown once for all of them.
    const needs = new Map(); // batch -> { instances, vertices, indices }
    for (const item of todo) {
      item.far = farFrom(extentOf(item.piece.shape, item.display));
      item.slots.forEach((slot, n) => {
        if (item.reuse[n] >= 0) return;
        const batch = batchFor(slot.paint);
        if (!needs.has(batch)) needs.set(batch, { instances: 0, vertices: 0, indices: 0 });
        const need = needs.get(batch);
        need.instances += 1;
        if (!batch.shapes.has(slot.key) && !batch.pending.has(slot.key)) {
          const made = shapeFor(item.display, item.list, slot, item.far);
          batch.pending.set(slot.key, made);
          need.vertices += made.vertices;
          need.indices += made.indices;
        }
      });
    }
    for (const [batch, need] of needs) reserve(batch, need.instances, need.vertices, need.indices);

    for (const item of todo) {
      const { id, piece, owner, at, rec, far } = item;
      const moved = rec && !(rec.x === at.x && rec.y === at.y && rec.z === at.z);
      const made = item.slots.map((slot, n) => {
        if (item.reuse[n] >= 0) {
          const have = rec.groups[item.reuse[n]];
          if (moved) write(have.batch, have.instance, have.shape, aim(far, at.x, at.y, at.z));
          return have;
        }
        const batch = batchFor(slot.paint);
        const shape = batch.shapes.get(slot.key) ?? addShape(batch, slot.key);
        const instance = batch.mesh.addInstance(shape.id);
        batch.live += 1;
        shape.users += 1;
        last.instancesAdded += 1;
        write(batch, instance, shape, aim(far, at.x, at.y, at.z));
        if (!owners.has(batch.mesh)) owners.set(batch.mesh, new Map());
        owners.get(batch.mesh).set(instance, id);
        const made = { batch, shape, key: slot.key, paint: slot.paint, parts: slot.parts, instance };
        if (tints.has(id)) tintSlot(made, tints.get(id));
        return made;
      });
      // Where the element lies in the model, for the model's middle.
      const { min, max } = extentOf(piece.shape, item.display);
      const low = [at.x + min[0], at.y + min[1], at.z + min[2]];
      const high = [at.x + max[0], at.y + max[1], at.z + max[2]];
      held.set(id, { owner, piece, list: item.list, partPaints: item.partPaints, x: at.x, y: at.y, z: at.z, low, high, groups: made });
      for (let k = 0; k < 3; k += 1) {
        reach.min[k] = Math.min(reach.min[k], low[k]);
        reach.max[k] = Math.max(reach.max[k], high[k]);
      }
      last.elements += 1;
    }
    for (const batch of batches.values()) batch.pending.clear();
  }

  return {
    /** The group to add to the scene: one batched mesh per paint, positioned at the origin. */
    group,

    /** Draws `piece` (`{ el: { id, kind, placement }, shape }`) as element `id`, writing only what differs. */
    put(piece, owner = '') {
      change(() => putAll([piece], owner));
    },

    /** Stops drawing element `id`. */
    drop(id) {
      change(() => forget(id));
    },

    /**
     * Draws exactly `pieces` of `owner` and drops that owner's elements that are not among them:
     * the view's `update(pieces)`. Pieces without a shape are not drawn.
     */
    sync(pieces, owner = '') {
      change(() => {
        const list = [...pieces];
        putAll(list, owner);
        const seen = new Set(list.map((piece) => piece.el.id));
        for (const [id, rec] of held) if (rec.owner === owner && !seen.has(id)) forget(id);
      });
    },

    /**
     * Draws `pieces` as `owner`'s, writing only what differs, and drops nothing: a feeder that
     * brings a model in as it arrives (core/view3d/feeders/model.js) puts what has come, where
     * `sync` is for one that always holds the whole list. A piece of another owner is the caller's
     * to leave out (`ownerOf`): the store gives an element to whoever put it last.
     */
    putMany(pieces, owner = '') {
      change(() => putAll([...pieces], owner));
    },

    /** Stops drawing each of `ids`, in one change. */
    dropMany(ids) {
      change(() => {
        for (const id of ids) forget(id);
      });
    },

    /** Who holds element `id` (the `owner` it was last put with), or undefined when it is not held. */
    ownerOf: (id) => held.get(id)?.owner,

    /**
     * What the held elements reach, in model mm as { min: [x, y, z], max: [x, y, z] } (z up), or null
     * when nothing is held. A box around the shapes' own boxes, so it may be a little larger than
     * what is drawn.
     */
    extent: () => (held.size === 0 ? null : { min: [...reach.min], max: [...reach.max] }),

    /** Drops everything of `owner`, or everything when none is named (a model closing). */
    clear(owner) {
      change(() => {
        for (const [id, rec] of held) if (owner === undefined || rec.owner === owner) forget(id);
      });
    },

    has: (id) => held.has(id),

    /** Every element held, by ID. */
    ids: () => [...held.keys()],

    /** The element a slot is drawn for: the element ID of `instance` in the batched mesh `mesh`, or undefined. */
    idAt: (mesh, instance) => owners.get(mesh)?.get(instance),

    /** What element `id` was put as (`{ id, kind, placement }`), or undefined when it is not held. */
    elementOf: (id) => held.get(id)?.piece.el,

    /**
     * Calls `visit(a, b, c)` for each triangle element `id` is drawn with, its corners where they are in
     * the scene (three.js's coordinates, y up), as vectors used again for the next triangle, until
     * `visit` answers true.
     */
    triangles(id, visit) {
      const corners = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
      const place = new THREE.Matrix4();
      for (const slot of held.get(id)?.groups ?? []) {
        const { mesh } = slot.batch;
        mesh.updateMatrixWorld(true);
        mesh.getMatrixAt(slot.instance, place).premultiply(mesh.matrixWorld);
        const range = mesh.getGeometryRangeAt(slot.shape.id);
        const position = mesh.geometry.getAttribute('position');
        const index = mesh.geometry.index;
        for (let i = range.indexStart; i + 2 < range.indexStart + range.indexCount; i += 3) {
          for (let k = 0; k < 3; k += 1) corners[k].fromBufferAttribute(position, index.getX(i + k)).applyMatrix4(place);
          if (visit(corners[0], corners[1], corners[2]) === true) return;
        }
      }
    },

    /**
     * Draws each element of `colours` (element ID to a three.js colour) in that colour over its paints,
     * and every other element in its paints, until it is asked again; an element put later is drawn so too.
     */
    tint(colours) {
      for (const [id, colour] of tints) {
        if (colours.get(id)?.equals(colour)) continue;
        for (const slot of held.get(id)?.groups ?? []) tintSlot(slot, null);
        tints.delete(id);
      }
      for (const [id, colour] of colours) {
        if (tints.get(id)?.equals(colour)) continue;
        tints.set(id, colour.clone());
        for (const slot of held.get(id)?.groups ?? []) tintSlot(slot, colour);
      }
    },

    /** The elements drawn in a colour of their own (`tint`), each with its colour as a hex number. */
    tinted: () => new Map([...tints].map(([id, colour]) => [id, colour.getHex()])),

    /**
     * Where element `id` is held, one entry per slot (its parts painted alike are one): the batch's
     * mesh, the instance, the geometry in it, which of the display's parts it joins (`parts`) and the
     * cell block it lies in (`block`, blocks.js).
     */
    slots: (id) => (held.get(id)?.groups ?? []).map((slot) => ({
      mesh: slot.batch.mesh, instance: slot.instance, geometry: slot.shape.id, parts: [...slot.parts],
      block: blocks.blockOf(slot.batch.mesh, slot.instance),
    })),

    /**
     * Leaves out of the draw every cell block wholly outside what `camera` sees and draws the others
     * (blocks.js); with no camera, draws every block. The view asks for it before each frame
     * (steps/cells.js); a slot written since is drawn until it is asked again.
     *
     * @returns {{ tested: number, hidden: number, changed: number, walked: number, reshaped: number }}
     *   (blocks.js's `cull`)
     */
    cull: (camera) => blocks.cull(camera, group),

    /** What the store holds and what its last change wrote, as plain numbers (measure.js reads it). */
    inspect() {
      return {
        elements: held.size,
        origin: origin && { ...origin },
        last: { ...last },
        cells: blocks.inspect(),
        batches: [...batches.values()].map((batch) => ({
          mesh: batch.mesh,
          shapes: batch.shapes.size,
          instances: batch.live,
          instanceRoom: batch.roomInstances,
          vertices: batch.used,
          vertexTail: batch.tail,
          vertexRoom: batch.roomVertices,
          indices: batch.usedIndices,
          indexTail: batch.indexTail,
          indexRoom: batch.roomIndices,
        })),
      };
    },
  };
}
