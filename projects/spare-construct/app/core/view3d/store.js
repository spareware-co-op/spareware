// The 3D view's scene store: what is on the graphics card for the open model's elements, and the
// only thing that writes to it (piece A116, the first of the 3D view's pieces).
//
// What it is. One batched mesh per paint, each with room to grow. An element is held as one slot per
// part (a layered wall's layers are its parts, each in its material's paint); a slot is one instance
// of a shape stored once in its paint's batch. A shape is keyed as the view always keyed it (the
// element's body, and for a part which part it is, what it is made of and where it lies), with a
// count of the slots that use it, so every door of one type is one shape drawn many times.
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
// Depends on: nothing of the page. The three.js module, the paints and the part-to-paint rule are
// handed in (as view3d.js hands them), and the elements are handed in by a feeder. Nothing here is
// rebuilt while the 3D view is hidden: the viewport only asks a feeder to feed while it is shown.
//
// Interim: the corners are still sent as before (unshared, a direction on each); piece A117 moves
// that choice into its own file (mesh.js) and lightens it. This file holds `cornersOf` until then.
// While the library's per-frame sort and per-item test are on (its default, which piece A120
// switches off), it rebuilds the list of what to draw every frame, so slots may change at any time.

const FAR = 100000; // mm: a shape reaching further than this from its own zero is in the model's own coordinates
const ROUND = 1000; // mm: the origin is a whole number of metres
const RECENTRE = 1000000; // mm: the model's middle may be this far from the origin; further, the origin is taken again
const GROW = 1.5; // a full batch becomes this much bigger
const HEADROOM = 1.25; // a new batch is made this much bigger than what it first holds
const PACK = 0.25; // gaps are packed when they hold more than this part of a batch's corners
const LEAST = { instances: 64, vertices: 4096 }; // the smallest batch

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
  const held = new Map(); // element id -> { owner, piece, x, y, z, low, high, parts: [{ batch, shape, key, paint, instance }] }
  const unused = new Set(); // shapes whose count reached zero in this change, deleted when it ends
  const reach = { min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] }; // model mm
  const spot = new THREE.Matrix4();
  const scratch = new THREE.Box3();
  const shift = new THREE.Vector3();
  let origin = null; // { x, y, z } in model mm, or null while nothing is held
  let last = blank();

  // --- What a piece is made of ---

  const keysOf = new WeakMap(); // a display -> { body, list }: its parts' keys, for the body they were made for
  /** The keys of a display's parts (one entry with no part for a shape drawn whole). */
  function partsOf(body, display) {
    let known = keysOf.get(display);
    if (!known || known.body !== body) {
      const parts = display.parts?.length ? display.parts : [null];
      // One body may be drawn in parts that differ (a layered wall's one box), so a part is told
      // apart by what it is made of and where it lies too.
      known = {
        body,
        list: parts.map((part, n) => ({
          part,
          key: part ? `${body}#${n}#${part.material}#${(part.outline ?? []).join(';')}` : body,
        })),
      };
      keysOf.set(display, known);
    }
    return known.list;
  }

  const paintOf = (part, el) => (part && partPaint(part.material)) || paints[el.kind] || paints.other;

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
   * A shape's finest display, or one part of it, as triangles three.js can light: unshared corners,
   * so faces stay flat, in three.js's axes (model z is up) with the origin taken off when `far`.
   * Returns the geometry, how many corners it has and its box in the batch's own coordinates.
   */
  function cornersOf(mesh, part, far) {
    const { positions } = mesh;
    const indices = part
      ? mesh.indices.slice(part.triangles[0] * 3, (part.triangles[0] + part.triangles[1]) * 3)
      : mesh.indices;
    const [ox, oy, oz] = far ? [origin.x, origin.y, origin.z] : [0, 0, 0];
    const points = new Float32Array(positions.length);
    for (let i = 0; i < positions.length; i += 3) {
      points[i] = positions[i] - ox;
      points[i + 1] = positions[i + 2] - oz;
      points[i + 2] = positions[i + 1] - oy;
    }
    const indexed = new THREE.BufferGeometry();
    indexed.setAttribute('position', new THREE.BufferAttribute(points, 3));
    indexed.setIndex(indices);
    const geometry = indexed.toNonIndexed();
    geometry.computeVertexNormals();
    indexed.dispose();
    const corners = geometry.getAttribute('position');
    const box = new THREE.Box3().setFromBufferAttribute(corners);
    return { geometry, vertices: corners.count, box };
  }

  // --- Batches: one per paint, with room to grow ---

  function batchFor(paint) {
    let batch = batches.get(paint);
    if (!batch) {
      batch = {
        paint, mesh: null, shapes: new Map(), pending: new Map(), live: 0, used: 0, tail: 0,
        roomInstances: 0, roomVertices: 0, box: new THREE.Box3(), touched: false,
      };
      batches.set(paint, batch);
    }
    return batch;
  }

  /** Makes room in a batch for `instances` more slots and `vertices` more corners. */
  function reserve(batch, instances, vertices) {
    const slots = batch.live + instances;
    if (!batch.mesh) {
      batch.roomInstances = Math.max(LEAST.instances, Math.ceil(slots * HEADROOM));
      batch.roomVertices = Math.max(LEAST.vertices, Math.ceil(vertices * HEADROOM));
      batch.mesh = new THREE.BatchedMesh(batch.roomInstances, batch.roomVertices, 0, batch.paint);
      group.add(batch.mesh);
      return;
    }
    if (slots > batch.roomInstances) {
      batch.roomInstances = Math.max(slots, Math.ceil(batch.roomInstances * GROW));
      batch.mesh.setInstanceCount(batch.roomInstances);
      last.grown += 1;
    }
    if (batch.tail + vertices > batch.roomVertices) {
      if (batch.tail > batch.used) pack(batch);
      if (batch.tail + vertices > batch.roomVertices) {
        batch.roomVertices = Math.max(batch.tail + vertices, Math.ceil(batch.roomVertices * GROW));
        batch.mesh.setGeometrySize(batch.roomVertices, 0);
        last.grown += 1;
      }
    }
  }

  /** Moves every live shape's corners down over the gaps deleted shapes left. */
  function pack(batch) {
    batch.mesh.optimize();
    batch.tail = batch.used;
    last.packed += 1;
  }

  function disposeBatch(batch) {
    if (batch.mesh) {
      group.remove(batch.mesh);
      batch.mesh.dispose();
      batch.mesh = null;
    }
    batch.shapes.clear();
    batches.delete(batch.paint);
  }

  /** Stores a shape that was made ahead in `batch.pending`. */
  function addShape(batch, key) {
    const { geometry, vertices, box } = batch.pending.get(key);
    batch.pending.delete(key);
    const id = batch.mesh.addGeometry(geometry);
    geometry.dispose();
    const range = batch.mesh.getGeometryRangeAt(id);
    batch.tail = range.vertexStart + range.reservedVertexCount;
    batch.used += vertices;
    const shape = { batch, key, id, vertices, box, users: 0 };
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
    batch.touched = true;
    last.matrices += 1;
  }

  function release(part) {
    part.batch.mesh.deleteInstance(part.instance);
    part.batch.live -= 1;
    part.shape.users -= 1;
    if (part.shape.users === 0) unused.add(part.shape);
    last.instancesRemoved += 1;
  }

  function forget(id) {
    const rec = held.get(id);
    if (!rec) return;
    for (const part of rec.parts) release(part);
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
      if (batch.tail - batch.used > PACK * batch.roomVertices) pack(batch);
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
    // What has to be written: { id, piece, owner, display, keys, paints, kept, at, rec, far }, where
    // `kept[n]` says part n is held as it should be (same shape, same paint), so only its place is checked.
    const todo = [];
    for (const piece of pieces) {
      const id = piece.el.id;
      const rec = held.get(id);
      const display = piece.shape?.displays?.[0];
      if (!display?.mesh) {
        forget(id); // nothing to draw
        continue;
      }
      const keys = partsOf(piece.shape.body, display);
      const { x, y, z } = piece.el.placement;
      // The usual case first, with nothing made: held as it should be, in the same place.
      if (rec && rec.parts.length === keys.length) {
        let whole = true;
        for (let n = 0; n < keys.length && whole; n += 1) {
          whole = rec.parts[n].key === keys[n].key && rec.parts[n].paint === paintOf(keys[n].part, piece.el);
        }
        if (whole) {
          rec.piece = piece;
          rec.owner = owner;
          if (rec.x === x && rec.y === y && rec.z === z) continue; // nothing differs: nothing is written
        }
      }
      const paints = keys.map(({ part }) => paintOf(part, piece.el));
      const kept = keys.map(({ key }, n) => rec?.parts[n]?.key === key && rec.parts[n].paint === paints[n]);
      todo.push({ id, piece, owner, display, keys, paints, kept, at: { x, y, z }, rec });
    }
    if (todo.length === 0) return;
    if (origin === null) centreOn(todo);

    // A part that is not held as it should be is made again on its new shape; the old slots go
    // first, so their room is used.
    for (const { rec, kept } of todo) {
      if (!rec) continue;
      rec.parts.forEach((part, n) => {
        if (!kept[n]) release(part);
      });
    }

    // Shapes the batches do not hold are made ahead, so each batch is grown once for all of them.
    const needs = new Map(); // batch -> { instances, vertices }
    for (const item of todo) {
      item.far = farFrom(extentOf(item.piece.shape, item.display));
      item.keys.forEach(({ part, key }, n) => {
        if (item.kept[n]) return;
        const batch = batchFor(item.paints[n]);
        if (!needs.has(batch)) needs.set(batch, { instances: 0, vertices: 0 });
        const need = needs.get(batch);
        need.instances += 1;
        if (!batch.shapes.has(key) && !batch.pending.has(key)) {
          const made = cornersOf(item.display.mesh, part, item.far);
          batch.pending.set(key, made);
          need.vertices += made.vertices;
        }
      });
    }
    for (const [batch, need] of needs) reserve(batch, need.instances, need.vertices);

    for (const item of todo) {
      const { id, piece, owner, at, rec, far } = item;
      const moved = rec && !(rec.x === at.x && rec.y === at.y && rec.z === at.z);
      const parts = item.keys.map(({ key }, n) => {
        if (item.kept[n]) {
          const part = rec.parts[n];
          if (moved) write(part.batch, part.instance, part.shape, aim(far, at.x, at.y, at.z));
          return part;
        }
        const batch = batchFor(item.paints[n]);
        const shape = batch.shapes.get(key) ?? addShape(batch, key);
        const instance = batch.mesh.addInstance(shape.id);
        batch.live += 1;
        shape.users += 1;
        last.instancesAdded += 1;
        write(batch, instance, shape, aim(far, at.x, at.y, at.z));
        return { batch, shape, key, paint: item.paints[n], instance };
      });
      // Where the element lies in the model, for the model's middle.
      const { min, max } = extentOf(piece.shape, item.display);
      const low = [at.x + min[0], at.y + min[1], at.z + min[2]];
      const high = [at.x + max[0], at.y + max[1], at.z + max[2]];
      held.set(id, { owner, piece, x: at.x, y: at.y, z: at.z, parts, low, high });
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

    /** Drops everything of `owner`, or everything when none is named (a model closing). */
    clear(owner) {
      change(() => {
        for (const [id, rec] of held) if (owner === undefined || rec.owner === owner) forget(id);
      });
    },

    has: (id) => held.has(id),

    /** Where element `id` is held, one entry per part: the batch's mesh, the instance and the geometry in it. */
    slots: (id) => (held.get(id)?.parts ?? []).map((part) => ({ mesh: part.batch.mesh, instance: part.instance, geometry: part.shape.id })),

    /** What the store holds and what its last change wrote, as plain numbers (measure.js reads it). */
    inspect() {
      return {
        elements: held.size,
        origin: origin && { ...origin },
        last: { ...last },
        batches: [...batches.values()].map((batch) => ({
          mesh: batch.mesh,
          shapes: batch.shapes.size,
          instances: batch.live,
          instanceRoom: batch.roomInstances,
          vertices: batch.used,
          vertexTail: batch.tail,
          vertexRoom: batch.roomVertices,
        })),
      };
    },
  };
}
