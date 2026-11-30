// The checks of the 3D view's scene store (app/core/view3d/store.js, piece A116): that it writes only
// what changed, that what it holds sits where the elements are, and that it grows, packs and takes
// its origin again without moving anything. One self-contained function, so the two-browser test can
// run it inside the page against the page's own three.js and view3d.js (`storeChecks.toString()`),
// and a developer can run it under Node against the repository's copy (`node view3d_store_checks.mjs`).
// It draws nothing: the pixels are compared by app/view3d-check.html.
//
// storeChecks(THREE, elementMeshes) -> [{ ok, label }]

export async function storeChecks(THREE, elementMeshes) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  const paint = (colour) => new THREE.MeshLambertMaterial({ color: colour });
  const paints = { wall: paint(0x888888), door: paint(0x2f6fb3), other: paint(0xc9c6bd) };
  const partPaints = { glass: paint(0x99ccff), timber: paint(0xaa7744) };
  const material = { glass: 'glass', timber: 'timber' }; // which paint a part's material has now: tests change it
  const partPaint = (name) => partPaints[material[name]] ?? null;

  // A box as the page's shapes come (plain lists, from JSON): corners in model mm, two triangles to a face.
  const corners = (x0, y0, z0, w, d, h) => {
    const out = [];
    for (const z of [z0, z0 + h]) for (const y of [y0, y0 + d]) for (const x of [x0, x0 + w]) out.push(x, y, z);
    return out;
  };
  const faces = [0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3];
  const solid = (body, x0, y0, z0, w, d, h) => ({
    body,
    bounds: { min: [x0, y0, z0], max: [x0 + w, y0 + d, z0 + h] },
    displays: [{ mesh: { positions: corners(x0, y0, z0, w, d, h), indices: [...faces] }, parts: [] }],
  });
  // Two boxes side by side drawn as two parts, each of its own material.
  const twoParts = (body, names) => {
    const a = corners(0, 0, 0, 500, 100, 2000);
    const b = corners(500, 0, 0, 500, 100, 2000);
    const shifted = Array.from(faces, (i) => i + 8);
    return {
      body,
      bounds: { min: [0, 0, 0], max: [1000, 100, 2000] },
      displays: [{
        mesh: { positions: [...a, ...b], indices: [...faces, ...shifted] },
        parts: [
          { material: names[0], outline: [[0, 0], [500, 0]], triangles: [0, 12] },
          { material: names[1], outline: [[500, 0], [1000, 0]], triangles: [12, 12] },
        ],
      }],
    };
  };
  const piece = (id, kind, at, shape) => ({ el: { id, kind, placement: { x: at[0], y: at[1], z: at[2] } }, shape });

  // Where element `id` is, as the store holds it: its parts' first corners in three.js's axes,
  // with the group's offset and the slot's matrix put back.
  const matrix = new THREE.Matrix4();
  const held = (view, id, part = 0) => {
    const slot = view.store.slots(id)[part];
    slot.mesh.getMatrixAt(slot.instance, matrix);
    const range = slot.mesh.getGeometryRangeAt(slot.geometry);
    const at = slot.mesh.geometry.getAttribute('position');
    const g = view.group.position;
    return [
      at.getX(range.vertexStart) + matrix.elements[12] + g.x,
      at.getY(range.vertexStart) + matrix.elements[13] + g.y,
      at.getZ(range.vertexStart) + matrix.elements[14] + g.z,
    ];
  };
  // Where the same corner should be: the shape's own corner and the piece's placement, model z up.
  const wanted = (p, part = null) => {
    const { mesh, parts } = p.shape.displays[0];
    const first = part === null || !parts.length ? mesh.indices[0] : mesh.indices[parts[part].triangles[0] * 3];
    const [x, y, z] = [mesh.positions[first * 3], mesh.positions[first * 3 + 1], mesh.positions[first * 3 + 2]];
    return [p.el.placement.x + x, p.el.placement.z + z, p.el.placement.y + y];
  };
  const near = (a, b) => a.every((v, k) => Math.abs(v - b[k]) < 0.05);
  const allWhereTheyAre = (view, pieces) =>
    pieces.every((p) => {
      const parts = p.shape.displays[0].parts.length || 1;
      for (let n = 0; n < parts; n += 1) if (!near(held(view, p.el.id, n), wanted(p, parts > 1 ? n : null))) return false;
      return true;
    });
  const wrote = (view) => view.store.inspect().last;

  // --- Writing only what differs ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const wallA = solid('wall-a', 0, 0, 0, 4000, 200, 3000);
    const wallB = solid('wall-b', 0, 0, 0, 2000, 200, 3000);
    const doorShape = solid('door', 0, 0, 0, 900, 300, 2100);
    const pieces = [
      piece('w1', 'wall', [0, 0, 0], wallA),
      piece('w2', 'wall', [0, 5000, 0], wallB),
      piece('d1', 'door', [1000, -50, 0], doorShape),
      piece('d2', 'door', [3000, 4950, 0], doorShape),
    ];
    view.update(pieces);
    let now = wrote(view);
    check(now.elements === 4 && now.instancesAdded === 4 && now.shapesAdded === 3, `a first update writes the four elements as four slots on three shapes (wrote ${now.elements} elements, ${now.instancesAdded} slots, ${now.shapesAdded} shapes)`);
    check(view.group.children.length === 2 && view.store.inspect().batches.every((b) => b.mesh.isBatchedMesh), 'one batched mesh for each paint used, two here');
    check(allWhereTheyAre(view, pieces), 'every element is held where it is placed');
    check(view.store.inspect().origin.x === 0 && view.store.inspect().origin.y === 0 && view.group.position.length() === 0, 'a model near zero keeps the origin at zero, so the picture is as it was');

    view.update(pieces);
    now = wrote(view);
    check(now.elements === 0 && now.matrices === 0 && now.instancesAdded === 0 && now.instancesRemoved === 0 && now.shapesAdded === 0 && now.shapesRemoved === 0, 'the same update again writes nothing');

    const copies = pieces.map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement } } }));
    view.update(copies);
    check(wrote(view).matrices === 0 && wrote(view).elements === 0, 'new objects with the same body, paint and placement write nothing');

    const moved = copies.map((p) => (p.el.id === 'w2' ? { ...p, el: { ...p.el, placement: { x: 70, y: 5000, z: 0 } } } : p));
    view.update(moved);
    now = wrote(view);
    check(now.elements === 1 && now.matrices === 1 && now.instancesAdded === 0 && now.shapesAdded === 0, `one wall moved writes one matrix (wrote ${now.matrices})`);
    check(allWhereTheyAre(view, moved), 'and it is where it moved to');

    const longer = moved.map((p) => (p.el.id === 'w1' ? { ...p, shape: solid('wall-a2', 0, 0, 0, 4500, 200, 3000) } : p));
    view.update(longer);
    now = wrote(view);
    check(now.shapesAdded === 1 && now.shapesRemoved === 1 && now.instancesAdded === 1 && now.instancesRemoved === 1, 'a wall whose body changed gets the new shape, and the old shape goes with its last slot');
    check(allWhereTheyAre(view, longer), 'and every element is still where it is placed');

    const lessOne = longer.filter((p) => p.el.id !== 'd2');
    view.update(lessOne);
    now = wrote(view);
    check(now.dropped === 1 && now.instancesRemoved === 1 && now.shapesRemoved === 0 && !view.store.has('d2'), 'an element left out is dropped, and the door shape stays for the other door');
    view.update(lessOne.filter((p) => p.el.id !== 'd1'));
    check(wrote(view).shapesRemoved === 1 && view.store.inspect().batches.length === 1, 'the last door going takes the shape, and then its batch');

    view.update([...lessOne, { ...piece('x1', 'wall', [0, 0, 0], null) }]);
    check(!view.store.has('x1'), 'a piece without a shape is not drawn');
    view.update([]);
    check(view.store.inspect().elements === 0 && view.group.children.length === 0 && view.store.inspect().origin === null, 'updating with nothing empties the store, and the origin goes');
  }

  // --- Parts, and a part's paint changing ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const layered = piece('l1', 'wall', [0, 0, 0], twoParts('layers', ['glass', 'timber']));
    view.update([layered]);
    check(view.store.inspect().batches.length === 2 && view.store.inspect().batches.every((b) => b.instances === 1), 'a shape of two parts in two paints is two slots in two batches');
    check(allWhereTheyAre(view, [layered]), 'each part is where it is placed');
    material.glass = 'timber';
    view.update([layered]);
    const now = wrote(view);
    check(view.store.inspect().batches.length === 1 && now.instancesAdded === 1 && now.instancesRemoved === 1, 'a part whose paint changed moves to its new paint, and only that part');
    check(allWhereTheyAre(view, [layered]), 'and both parts are where they were');
    material.glass = 'glass';
  }

  // --- Growing, packing and the origin ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const pieces = [];
    for (let i = 0; i < 300; i += 1) pieces.push(piece(`g${i}`, 'wall', [i * 1500, (i % 7) * 900, 0], solid(`g-body-${i % 40}`, 0, 0, 0, 1000 + (i % 40), 200, 3000)));
    for (let i = 0; i < pieces.length; i += 25) view.update(pieces.slice(0, i + 25));
    check(view.store.inspect().elements === 300 && view.store.inspect().batches[0].instances === 300, 'three hundred elements put in a few at a time are all held');
    check(allWhereTheyAre(view, pieces), 'after the batch grew, every element is where it is placed');

    // Every element takes a new body, over and over, so gaps are left and packed.
    let current = pieces;
    let packed = 0;
    for (let round = 0; round < 6; round += 1) {
      current = current.map((p, i) => ({ ...p, shape: solid(`r${round}-body-${i}`, 0, 0, 0, 1200 + i, 200, 3000) }));
      view.update(current);
      packed += wrote(view).packed;
    }
    const [batch] = view.store.inspect().batches;
    check(packed > 0 && batch.vertexTail - batch.vertices <= batch.vertexRoom / 4, `gaps from changed bodies are packed (packed ${packed} times; ${batch.vertexTail - batch.vertices} corners of gaps in room for ${batch.vertexRoom})`);
    check(allWhereTheyAre(view, current), 'after packing, every element is where it is placed');
  }
  {
    // A site far from zero: near shapes take the origin off their placement, shapes in the model's own coordinates off their corners.
    const view = elementMeshes(THREE, paints, partPaint);
    const base = 1.7e6;
    const pieces = [
      piece('n1', 'wall', [base, base + 2000, 0], solid('near', 0, 0, 0, 3000, 200, 3000)),
      piece('n2', 'wall', [base + 8000, base, 3000], solid('near', 0, 0, 0, 3000, 200, 3000)),
      piece('f1', 'wall', [0, 0, 0], solid('far-1', base + 100, base + 5000, 0, 4000, 200, 3000)),
      piece('f2', 'wall', [0, 0, 3000], solid('far-2', base + 6000, base + 5000, 0, 4000, 200, 3000)),
    ];
    view.update(pieces);
    const { origin } = view.store.inspect();
    check(origin && Math.abs(origin.x - base) < 20000 && Math.abs(origin.y - base) < 20000, `the origin is taken at the model's middle (${origin?.x}, ${origin?.y}, ${origin?.z})`);
    check(origin && origin.x % 1000 === 0 && origin.y % 1000 === 0 && origin.z % 1000 === 0, 'in whole metres');
    check(allWhereTheyAre(view, pieces), 'a model 1.7 km from zero has every element where it is placed');
    const closeIn = [...view.group.children].every((m) => m.geometry.getAttribute('position').array.every((v) => Math.abs(v) < 20000));
    check(closeIn, 'and no corner is held more than 20 m from the origin, so it keeps its millimetres');

    // The model moves 8 km away: the origin is taken again, and nothing moves.
    const away = pieces.map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + 8e6 } } }));
    view.update(away);
    const again = view.store.inspect();
    check(again.last.rebuilt === 1 && Math.abs(again.origin.x - (origin.x + 8e6)) < 20000, 'when the model\'s middle drifts over a kilometre from the origin, the origin is taken again');
    check(allWhereTheyAre(view, away), 'and every element is where it is placed');
    view.update(away);
    check(wrote(view).elements === 0 && wrote(view).rebuilt === 0, 'and the next identical update writes nothing');
  }
  {
    // Two feeders: each owns its elements, and an update of one leaves the other's alone.
    const view = elementMeshes(THREE, paints, partPaint);
    const one = [piece('a1', 'wall', [0, 0, 0], solid('s', 0, 0, 0, 1000, 200, 3000))];
    const two = [piece('b1', 'door', [2000, 0, 0], solid('d', 0, 0, 0, 900, 300, 2100))];
    view.store.sync(one, 'level');
    view.store.sync(two, 'far');
    view.store.sync([], 'level');
    check(!view.store.has('a1') && view.store.has('b1'), 'an update for one owner drops only that owner\'s elements');
    view.store.clear();
    check(view.store.inspect().elements === 0, 'clearing takes everything');
  }
  return results;
}

// Under Node: the repository's three.js and view3d.js, and a count of what failed.
if (typeof process !== 'undefined' && process.argv[1] && import.meta.url.endsWith(process.argv[1].split(/[\\/]/).pop())) {
  const { fileURLToPath, pathToFileURL } = await import('node:url');
  const { resolve, dirname } = await import('node:path');
  const here = dirname(fileURLToPath(import.meta.url));
  const root = resolve(here, '../../../../..');
  const THREE = await import(pathToFileURL(resolve(root, 'design/vendor/three-0.170.0/build/three.module.min.js')).href);
  const { elementMeshes } = await import(pathToFileURL(resolve(root, 'projects/spare-construct/app/view3d.js')).href);
  const results = await storeChecks(THREE, elementMeshes);
  for (const { ok, label } of results) console.log(`${ok ? 'PASS' : 'FAIL'}  ${label}`);
  process.exit(results.every((r) => r.ok) ? 0 : 1);
}
