console.log('\n   Drawing and deleting');
// Covers: app/tools/architecture/wall.js app/tools/architecture/wall-draw.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
// The wall tool's top as the page chose it before a new wall's default became Unconnected at
// 8000 mm (piece A171): the level after the plan's, or Unconnected at 3000 mm on the highest. The
// sections written before then choose it on the options bar once the tool is up, so the walls they
// draw are as they were; the wall tool's own section reads the new default.
const wallTopAsBefore = async (page) => {
  await page.waitForSelector('#optbar select[data-key="wall-top"]');
  await page.waitForFunction(() => Boolean(window.spare.levelList?.levels?.length));
  const top = await page.evaluate(() => {
    const levels = window.spare.levelList.levels;
    const here = window.spare.planLevel?.id ?? (S.view === 'l2' ? '2' : '1');
    const at = levels.findIndex((level) => level.id === here);
    return (at >= 0 && levels[at + 1]?.id) || '';
  });
  await page.locator('#optbar select[data-key="wall-top"]').selectOption(top);
  await page.waitForFunction((want) => window.spare.wallTool.top === want, top);
  if (top !== '') return;
  await page.locator('#optbar input[data-key="wall-height"]').fill('3000 mm');
  await page.locator('#optbar input[data-key="wall-height"]').press('Enter');
  await page.waitForFunction(() => window.spare.wallTool.height === '3000 mm');
};
const newWall = () =>
  [...document.querySelectorAll('g.element')].find((g) => /^W-[0-9a-f]{8}$/.test(g.dataset.id))
    ?.dataset.id;
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
// Taken up the first time, the wall tool's top is Unconnected at 8000 mm, as the other program's
// template has it; what Anna picks is kept until she leaves the page.
await anna.waitForSelector('#optbar input[data-key="wall-height"]');
const firstTop = await anna.evaluate(() => [document.querySelector('#optbar select[data-key="wall-top"]').value, document.querySelector('#optbar input[data-key="wall-height"]').value]);
check(firstTop.join() === ',8000 mm', `the wall tool's top starts Unconnected, 8000 mm high (${firstTop})`);
await wallTopAsBefore(anna);
const chosenTop = await anna.locator('#optbar select[data-key="wall-top"]').inputValue();
const area = await anna.locator('#pv-canvas').boundingBox();
await anna.mouse.click(area.x + area.width * 0.3, area.y + area.height * 0.55);
await anna.mouse.click(area.x + area.width * 0.6, area.y + area.height * 0.55);
await ben.waitForFunction(newWall);
pass("Anna's new wall appears in Ben's browser");
const wallId = await ben.evaluate(newWall);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#optbar select[data-key="wall-top"]');
check((await anna.locator('#optbar select[data-key="wall-top"]').inputValue()) === chosenTop, `taken up again, the wall tool keeps the top Anna picked (${chosenTop})`);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
const wallBox = await box(anna, wallId);
await anna.mouse.click(wallBox.x + wallBox.width / 2, wallBox.y + wallBox.height / 2);
await ben.waitForFunction(() =>
  [...document.querySelectorAll('g.element')].some((g) => /^D-[0-9a-f]{8}$/.test(g.dataset.id)),
);
pass('and so does a door placed on it');
const hosted = await ben.evaluate(() => {
  const door = [...window.spare.elements.values()].find((p) => /^D-[0-9a-f]{8}$/.test(p.el.id));
  return { id: door.el.id, face: door.el.references[0], along: door.el.props['@host.along'] };
});
check(
  hosted.face.element === wallId && hosted.face.kind === 'face' && /^length:q0:/.test(hosted.along),
  'hosted on a named face of that wall at an offset along it, not on the wall',
);
await anna.keyboard.press('Escape');
const wallBoxAgain = await box(anna, wallId);
await anna.mouse.click(wallBoxAgain.x + 20, wallBoxAgain.y + wallBoxAgain.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await anna.waitForFunction(() =>
  document.getElementById('toast-m').textContent.includes('still hosts 1 element'),
);
pass('a wall with a door on it is not deleted, and the server says why');
const doorBox = await box(anna, hosted.id);
await anna.mouse.click(doorBox.x + doorBox.width / 2, doorBox.y + doorBox.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction(
  (id) => !document.querySelector(`g.element[data-id="${id}"]`),
  hosted.id,
);
const wallBoxLast = await box(anna, wallId);
await anna.mouse.click(wallBoxLast.x + 20, wallBoxLast.y + wallBoxLast.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction(
  (id) => !document.querySelector(`g.element[data-id="${id}"]`),
  wallId,
);
pass("deleting the door and then the wall takes them off Ben's screen");

// The 3D view's scene store (app/core/view3d/store.js, piece A116): that it writes only what changed,
// that what it holds sits where the elements are, and that it grows, packs and takes its origin again
// without moving anything. One self-contained function, so it runs inside Anna's page against the
// page's own three.js and view3d.js (`storeChecks.toString()`); it draws nothing (the pixels are
// compared by app/view3d-check.html). Between the two markers so that a developer can lift it out and
// run it under Node against the repository's three.js: [{ ok, label }] = await storeChecks(THREE, elementMeshes).
// --- the 3D store's checks, begin ---
async function storeChecks(THREE, elementMeshes) {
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
  // Every triangle wound outward as the model's shapes are (the volume they enclose is positive).
  const faces = [0, 3, 1, 0, 2, 3, 4, 7, 6, 4, 5, 7, 0, 5, 4, 0, 1, 5, 2, 7, 3, 2, 6, 7, 0, 6, 2, 0, 4, 6, 1, 7, 5, 1, 3, 7];
  const solid = (body, x0, y0, z0, w, d, h) => ({
    body,
    bounds: { min: [x0, y0, z0], max: [x0 + w, y0 + d, z0 + h] },
    displays: [{ mesh: { positions: corners(x0, y0, z0, w, d, h), indices: [...faces] }, parts: [] }],
  });
  // Boxes side by side drawn as parts, each of its own material (`names`), each 500 mm wide; `lift`
  // raises the first one's outline, so the same body can be drawn in parts that lie differently.
  const layered = (body, names, lift = 0) => {
    const positions = [];
    const indices = [];
    names.forEach((_, n) => {
      positions.push(...corners(n * 500, 0, 0, 500, 100, 2000));
      indices.push(...Array.from(faces, (i) => i + n * 8));
    });
    return {
      body,
      bounds: { min: [0, 0, 0], max: [names.length * 500, 100, 2000] },
      displays: [{
        mesh: { positions, indices },
        parts: names.map((material, n) => ({
          material, outline: [[n * 500, n === 0 ? lift : 0], [n * 500 + 500, 0]], triangles: [n * 12, 12],
        })),
      }],
    };
  };
  const twoParts = (body, names) => layered(body, names);
  const piece = (id, kind, at, shape) => ({ el: { id, kind, placement: { x: at[0], y: at[1], z: at[2] } }, shape });

  // Where element `id` is, as the store holds it: its slots' first corners in three.js's axes,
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
  // Every slot of every element (parts painted alike are one slot) has its first corner where the first
  // of its parts' first corner should be.
  const allWhereTheyAre = (view, pieces) =>
    pieces.every((p) => {
      const slots = view.store.slots(p.el.id);
      const drawnInParts = p.shape.displays[0].parts.length > 0;
      return slots.length > 0 && slots.every((slot, n) => near(held(view, p.el.id, n), wanted(p, drawnInParts ? slot.parts[0] : null)));
    });
  const wrote = (view) => view.store.inspect().last;
  // What the card holds for one slot: its corners and indices (as the batch holds them), and the signed
  // volume its triangles enclose in three.js's axes. The model's shapes are wound outward (a positive
  // volume in the model's axes); the card's axes are the model's reflected and the triangles keep the order
  // they were given, so a shape wound outward as the model's are has a NEGATIVE volume here, a shape wound
  // inward a positive one, and a layer left out or counted twice shows in its size.
  const solidOf = (view, id, n = 0) => {
    const slot = view.store.slots(id)[n];
    const range = slot.mesh.getGeometryRangeAt(slot.geometry);
    const at = slot.mesh.geometry.getAttribute('position');
    const index = slot.mesh.geometry.getIndex();
    const [a, b, c] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
    let volume = 0;
    for (let i = range.indexStart; i < range.indexStart + range.indexCount; i += 3) {
      a.fromBufferAttribute(at, index.getX(i));
      b.fromBufferAttribute(at, index.getX(i + 1));
      c.fromBufferAttribute(at, index.getX(i + 2));
      volume += a.dot(b.clone().cross(c)) / 6;
    }
    return { vertices: range.vertexCount, indices: range.indexCount, volume, normals: Boolean(slot.mesh.geometry.getAttribute('normal')) };
  };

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
    check(view.store.inspect().batches.length === 1 && now.instancesAdded === 1 && now.instancesRemoved === 2, `parts that end up in one paint become one slot: the two old slots go and one comes (added ${now.instancesAdded}, removed ${now.instancesRemoved})`);
    check(view.store.slots('l1').length === 1 && view.store.slots('l1')[0].parts.join() === '0,1' && allWhereTheyAre(view, [layered]), 'and the one slot has both parts, where they were');
    material.glass = 'glass';
    view.update([layered]);
    check(view.store.slots('l1').length === 2 && allWhereTheyAre(view, [layered]), 'and when the paints differ again there are two slots');
  }

  // --- One slot for an element and a paint: the card is asked for fewer items ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    // Five layers in two paints: glass, timber, glass, timber, glass. Two elements of one body.
    const five = ['glass', 'timber', 'glass', 'timber', 'glass'];
    const a = piece('c1', 'wall', [0, 0, 0], layered('curtain', five));
    const b = piece('c2', 'wall', [0, 3000, 0], layered('curtain', five));
    view.update([a, b]);
    const slots = view.store.slots('c1');
    const now = wrote(view);
    check(slots.length === 2 && slots[0].parts.join() === '0,2,4' && slots[1].parts.join() === '1,3', 'an element of five layers in two paints is two slots, each with the layers of its paint');
    check(now.instancesAdded === 4 && now.shapesAdded === 2, `two such elements are four slots on two shapes (${now.instancesAdded} slots, ${now.shapesAdded} shapes)`);
    check(allWhereTheyAre(view, [a, b]), 'and each slot is where its first layer is placed');
    const glass = solidOf(view, 'c1', 0);
    const timber = solidOf(view, 'c1', 1);
    check(glass.vertices === 24 && glass.indices === 108 && timber.vertices === 16 && timber.indices === 72, `the layers of a paint are joined: three boxes are ${glass.vertices} corners and ${glass.indices} indices, two are ${timber.vertices} and ${timber.indices}`);
    const near1 = (v, w) => Math.abs(v - w) < Math.max(1, Math.abs(w)) * 1e-5;
    check(near1(glass.volume, -3 * 500 * 100 * 2000) && near1(timber.volume, -2 * 500 * 100 * 2000), "and the joined triangles keep the model's winding (outward in the model, so a negative volume in the card's reflected axes), the layers each there once");
    check(!glass.normals && !timber.normals, 'no direction is held for any corner');
    // The same body with a layer lying differently: the paint that layer is in gets a shape of its own, the other is shared.
    const c = piece('c3', 'wall', [0, 6000, 0], layered('curtain', five, 40));
    view.update([a, b, c]);
    check(wrote(view).shapesAdded === 1 && wrote(view).instancesAdded === 2, `the same body with one layer lying differently gets its own shape for that layer's paint and shares the other (${wrote(view).shapesAdded} shape, ${wrote(view).instancesAdded} slots added)`);
    // A layer whose material has no paint of its own is drawn in its element's paint: a slot of its own beside the glass.
    const other = ['glass', 'concrete', 'glass'];
    view.update([piece('c4', 'wall', [0, 9000, 0], layered('mixed', other))]);
    check(view.store.slots('c4').length === 2 && !view.store.has('c1'), "a layer whose material has no paint of its own is drawn in its element's paint, beside the glass layers");
  }

  // --- A solid is its corners once and its indices ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const wall = piece('s1', 'wall', [0, 0, 0], solid('solid', 0, 0, 0, 4000, 200, 3000));
    view.update([wall]);
    const one = solidOf(view, 's1');
    check(one.vertices === 8 && one.indices === 36, `a box is ${one.vertices} corners and ${one.indices} indices, not a corner for every triangle's corner`);
    check(Math.abs(one.volume + 4000 * 200 * 3000) < 4000 * 200 * 3000 * 1e-5, "and its triangles keep the model's winding and enclose the whole box (a negative volume in the card's reflected axes)");
    check(!one.normals, 'with no direction held for its corners');
    check([...view.group.children].every((m) => m.material.flatShading === true && m.material.side === THREE.DoubleSide), "the paints it draws with are set to work out each face's direction and to draw both sides");
    const first = view.store.inspect().batches[0];
    check(first.vertices === 8 && first.indices === 36, 'and the batch counts the corners and indices it holds');
    // A box wound inward gives the opposite sign, so the check above would catch a winding turned over.
    const inward = Array.from(faces, (_, i) => faces[i - (i % 3) + [0, 2, 1][i % 3]]);
    const turned = piece('s2', 'wall', [0, 0, 0], { ...solid('inward', 0, 0, 0, 4000, 200, 3000), displays: [{ mesh: { positions: corners(0, 0, 0, 4000, 200, 3000), indices: inward }, parts: [] }] });
    view.update([wall, turned]);
    check(solidOf(view, 's2').volume > 0, 'a box wound inward has a positive volume there, so the sign checked is the winding');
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
    // Past 65,535 corners a batch's indices need 32 bits: the library makes them again as the batch grows,
    // and what was written before must still draw the same shape.
    const view = elementMeshes(THREE, paints, partPaint);
    const many = [];
    for (let i = 0; i < 9000; i += 1) many.push(piece(`m${i}`, 'wall', [(i % 100) * 1200, Math.floor(i / 100) * 400, 0], solid(`m-body-${i}`, 0, 0, 0, 1000 + (i % 97), 200, 3000)));
    for (let i = 0; i < many.length; i += 1000) view.update(many.slice(0, i + 1000));
    const [batch] = view.store.inspect().batches;
    check(batch.vertices === 72000 && batch.mesh.geometry.getIndex().array instanceof Uint32Array, `a batch of ${batch.vertices} corners holds its indices in 32 bits`);
    const volume = (id, i) => (1000 + (i % 97)) * 200 * 3000;
    check([0, 4999, 8999].every((i) => Math.abs(solidOf(view, `m${i}`).volume + volume(`m${i}`, i)) < volume(`m${i}`, i) * 1e-5), 'and the shapes written before and after it grew past 16 bits are the shapes put in');
    check(allWhereTheyAre(view, many.filter((_, i) => i % 50 === 0)), 'and each of them is where it is placed');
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
  {
    // A feeder that brings its elements in as they arrive (putMany) and takes some away (dropMany); who holds an element
    // (ownerOf); what the held elements reach (extent).
    const view = elementMeshes(THREE, paints, partPaint);
    const { store } = view;
    check(store.extent() === null && store.ownerOf('x') === undefined, 'a store with nothing held has no extent and no owner for anything');
    const first = [piece('m1', 'wall', [0, 0, 0], solid('s', 0, 0, 0, 1000, 200, 3000)), piece('m2', 'wall', [4000, 0, 3000], solid('s', 0, 0, 0, 1000, 200, 3000))];
    store.putMany(first, 'model');
    check(store.has('m1') && store.has('m2') && store.ownerOf('m1') === 'model', 'putMany puts the pieces it is given for its owner');
    const reach = store.extent();
    check(reach.min.join() === '0,0,0' && reach.max.join() === '5000,200,6000', `the extent is the held shapes' box in model mm, z up (${reach.min}, ${reach.max})`);
    store.putMany([piece('m3', 'door', [9000, 3000, 0], solid('d', 0, 0, 0, 900, 300, 2100))], 'model');
    check(store.has('m1') && store.has('m3'), 'a later putMany drops nothing');
    check(store.extent().max.join() === '9900,3300,6000', 'and the extent grows with what is put');
    // Another owner takes an element over; the first owner's putMany of the rest leaves it where it is.
    store.sync([piece('m1', 'wall', [0, 100, 0], solid('s', 0, 0, 0, 1000, 200, 3000))], 'level');
    check(store.ownerOf('m1') === 'level' && store.ownerOf('m2') === 'model', 'an element another owner put belongs to that owner');
    store.dropMany(['m2', 'm3', 'nothing']);
    check(!store.has('m2') && !store.has('m3') && store.has('m1'), 'dropMany drops each element named, and one that is not held is no fault');
    check(store.extent().max.join() === '1000,300,3000', 'and the extent shrinks with what is dropped');
    store.dropMany(['m1']);
    check(store.extent() === null && store.inspect().elements === 0, 'with everything dropped the extent is null');
  }
  return results;
}
// --- the 3D store's checks, end ---

// The 3D view's pictures (app/core/view3d/compare.js, piece A117): the elements drawn by the view and by a
// reference view that holds an item for every part with corners of its own, from the same camera, in a
// canvas of its own in Anna's page (so in the test's browser, which draws in software). With the library's
// per-frame sort off every pixel must be equal; with it on, as the page draws, a pixel may differ only
// where the reference's own picture depends on the draw order. Self-contained, like storeChecks, so that
// it runs inside the page (`pictureChecks.toString()`).
async function pictureChecks(THREE, elementMeshes, compare) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  // Boxes, wound outward, as plain lists (as the page's shapes come from JSON).
  const faces = [0, 3, 1, 0, 2, 3, 4, 7, 6, 4, 5, 7, 0, 5, 4, 0, 1, 5, 2, 7, 3, 2, 6, 7, 0, 6, 2, 0, 4, 6, 1, 7, 5, 1, 3, 7];
  const box = (x, y, z, w, d, h) => {
    const out = [];
    for (const zz of [z, z + h]) for (const yy of [y, y + d]) for (const xx of [x, x + w]) out.push(xx, yy, zz);
    return out;
  };
  const solid = (body, w, d, h) => ({ body, bounds: { min: [0, 0, 0], max: [w, d, h] }, displays: [{ mesh: { positions: box(0, 0, 0, w, d, h), indices: [...faces] }, parts: [] }] });
  // A wall of layers (each [material, thickness]) across its thickness, the layers' faces touching.
  const layered = (body, length, layers, h) => {
    const positions = [];
    const indices = [];
    const parts = [];
    let across = 0;
    layers.forEach(([material, thickness], n) => {
      positions.push(...box(0, across, 0, length, thickness, h));
      indices.push(...faces.map((i) => i + n * 8));
      parts.push({ material, outline: [[0, across], [length, across]], triangles: [n * 12, 12] });
      across += thickness;
    });
    return { body, bounds: { min: [0, 0, 0], max: [length, across, h] }, displays: [{ mesh: { positions, indices }, parts }] };
  };
  const piece = (id, kind, x, y, shape) => ({ el: { id, kind, placement: { x, y, z: 0 } }, shape });
  // Plain walls, and doors that overlap them, in rooms 14 m by 10 m.
  const rooms = (n) => {
    const out = [];
    for (let i = 0; i < n; i += 1) {
      for (let j = 0; j < n; j += 1) {
        const [dx, dy, t] = [i * 14000, j * 10000, `${i}.${j}`];
        out.push(piece(`a${t}`, 'wall', dx, dy, solid('long', 12000, 200, 3000)), piece(`b${t}`, 'wall', dx, dy + 7800, solid('long', 12000, 200, 3000)));
        out.push(piece(`c${t}`, 'wall', dx, dy + 200, solid('side', 200, 7600, 3000)), piece(`d${t}`, 'wall', dx + 11800, dy + 200, solid('side', 200, 7600, 3000)));
        out.push(piece(`e${t}`, 'door', dx + 2500, dy - 50, solid('door', 900, 300, 2100)), piece(`f${t}`, 'door', dx + 9000, dy + 7750, solid('door', 900, 300, 2100)));
      }
    }
    return out;
  };
  // Walls of layers in three materials; the paints are made in the order gypsum, frame, cladding, so the
  // default layers first use them in the order of their ids and `backwards` first uses them against it.
  const walls = (n, backwards = false) => {
    const out = [];
    const layers = backwards
      ? [['cladding', 20], ['frame', 90], ['gypsum', 13], ['gypsum', 6], ['frame', 40]]
      : [['gypsum', 13], ['frame', 90], ['gypsum', 13], ['cladding', 20], ['gypsum', 6]];
    for (let i = 0; i < n; i += 1) for (let j = 0; j < n; j += 1) out.push(piece(`l${i}.${j}`, 'wall', i * 5000, j * 1800, layered(`layered-${i % 4}`, 4000 + (i % 4) * 500, layers, 2700)));
    return out;
  };
  const renamed = (pieces, round, every = 1) => pieces.map((p, i) => (i % every === 0 ? { ...p, shape: { ...p.shape, body: `${p.shape.body}~${round}` } } : p));
  const moved = (pieces) => pieces.map((p, i) => (i === 0 ? { ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + 50 } } } : p));
  const rooming = { camera: [-20000, 60000, 90000], look: [35000, 0, 25000] };
  const walling = { camera: [-8000, 22000, 34000], look: [32000, 0, 10000] };
  const same = (label, steps, target) => {
    const r = compare(THREE, elementMeshes, steps, target);
    check(r.drawn > 1000, `${label}: something is drawn (${r.drawn} pixels)`);
    check(r.differing === 0, `${label}: every pixel equal (${r.differing} differ, largest ${r.largest} of 255${r.differing ? `, first at ${JSON.stringify(r.where.slice(0, 3))}` : ''})`);
    const s = r.sorted;
    check(s.outside === 0, `${label}: with the sort on, no difference outside the reference's own order-dependent pixels (${s.differing} differ, ${s.ties} are ties, ${s.outside} outside${s.outside ? `, first at ${JSON.stringify(s.where.slice(0, 3))}` : ''})`);
  };
  const a = rooms(5);
  same('walls and doors that overlap them', [a], rooming);
  same('the same, one wall moved after the first picture', [a, moved(a)], rooming);
  same('the same, put in 20 at a time and its shapes replaced twice', [a.slice(0, 20), a.slice(0, 40), a, renamed(a, 0), renamed(a, 1)], rooming);
  const b = walls(8);
  same('walls of five layers in three materials, the layers of a paint joined', [b], walling);
  same('the same, put in 12 at a time and its shapes replaced twice', [b.slice(0, 12), b.slice(0, 24), b, renamed(b, 0), renamed(b, 1)], walling);
  same('the same, one wall moved after the first picture', [b, moved(b)], walling);
  same('the same, every third shape replaced (the slots freed are given out again)', [b, renamed(b, 0, 3), renamed(renamed(b, 0, 3), 1, 2)], walling);
  same('the same, every third wall put in after the others', [b.filter((_, i) => i % 3 !== 0), b], walling);
  const c = walls(8, true);
  same('walls whose layers first use the paints against the order of their ids', [c], walling);
  same('the same, put in 12 at a time and its shapes replaced twice', [c.slice(0, 12), c.slice(0, 24), c, renamed(c, 0), renamed(c, 1)], walling);
  return results;
}

// --- the whole model's checks, begin ---
// The whole model's keeper (app/core/view3d/whole.js, piece A118): how it reads a model by cell from the
// server, and keeps itself right, against a server of its own made here (the routes' answers, with every
// request counted). Self-contained like storeChecks, so that it runs inside the page
// (`wholeChecks.toString()`) and under Node.
async function wholeChecks(createWhole, cellGroups, paced) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  const BASE = '/api/projects/p/models/m';
  // A server of 600 cells in a row of 30 by 20, elements in some of them, three of them sharing one display.
  const cells = [];
  for (let x = 0; x < 30; x += 1) for (let y = 0; y < 20; y += 1) cells.push([x, y]);
  const mesh = (n) => ({ positions: [0, 0, 0, n, 0, 0, 0, n, 0], indices: [0, 1, 2] });
  const listed = (id, cell, display = `d-${id}`, body = `b-${id}`) => ({
    id, kind: 'wall', level: 'L1', elevation: 'length:q0:6400000', placement: { x: cell[0] * 5000, y: cell[1] * 5000, z: 0 },
    seated: true, body, bounds: { min: [0, 0, 0], max: [10, 10, 10] }, displays: [{ lod: 0, deviation: 0, id: display }, { lod: 1, deviation: 5, id: `${display}-coarse` }],
  });
  const model = new Map(); // id -> { listed, cell }
  const put = (id, cell, display, body) => model.set(id, { listed: listed(id, cell, display, body), cell });
  for (let n = 0; n < 40; n += 1) put(`E${n}`, cells[n * 15], n < 3 ? 'shared' : undefined);
  const asked = [];
  let running = 0;
  let most = 0;
  const lacking = new Set(); // display hashes the server no longer has (a rebuild since the cells answer): they come back as `missing`
  let onMissing = () => {}; // called with the hashes a displays answer lacked, to change the model as a rebuild would
  const broken = new Map(); // path -> how many more times it answers 500 before it answers
  const signals = new Map(); // path -> the abort signals its requests were handed
  const slow = new Map(); // path -> a promise it waits for
  // What the server says of `path` now; an answer is worked out when the request arrives and may be held back.
  const answer = (path) => {
    if (path === `${BASE}/cells/occupied`) return { through: 7, cells: [...new Set([...model.values()].map(({ cell }) => cell.join(':')))].map((c) => c.split(':').map(Number)) };
    if (path.startsWith(`${BASE}/cells?cells=`)) {
    const wanted = new Set(path.split('=')[1].split(','));
    return { through: 7, elements: [...model.values()].filter(({ cell }) => wanted.has(cell.join(':'))).map(({ listed: l }) => l).sort((a, b) => (a.id < b.id ? -1 : 1)) };
    }
    if (path.startsWith(`${BASE}/displays?hashes=`)) {
      // The batch route: { found: display by hash, missing: the hashes it has not }; a hash it lacks costs only that display.
      const hashes = path.split('=')[1].split(',');
      if (hashes.length > 64) throw Object.assign(new Error('too many'), { status: 400 });
      const missing = hashes.filter((hash) => lacking.has(hash));
      const found = hashes.filter((hash) => !lacking.has(hash));
      if (missing.length > 0) onMissing(missing); // after the answer is worked out, as a rebuild that came after it
      return {
        found: Object.fromEntries(found.map((hash) => [hash, { mesh: mesh(hash.length), parts: [], outline: [] }])),
        missing,
      };
    }
    if (path.startsWith(`${BASE}/shape/`)) {
    const id = path.split('/').pop().split('?')[0];
    const have = model.get(id);
    if (!have) throw Object.assign(new Error('not found'), { status: 404 });
    const l = have.listed;
    return {
      built: { input: `h-${id}`, level: l.level, elevation: l.elevation, placement: l.placement, cells: [have.cell], result: { shape: { body: l.body, bounds: l.bounds, displays: l.displays } } },
      display: { mesh: mesh(l.displays[0].id.length), parts: [], outline: [] },
    };
    }
    if (path.startsWith(`${BASE}/record/`)) return { kind: 'wall', placement: { x: 0, y: 0, z: 0 } };
    throw new Error(`the test server has no ${path}`);
  };
  const server = async (path, options) => {
    asked.push(path);
    if (options?.signal) signals.set(path, [...(signals.get(path) ?? []), options.signal]);
    running += 1;
    most = Math.max(most, running);
    try {
      if (broken.get(path) > 0) {
        broken.set(path, broken.get(path) - 1);
        throw Object.assign(new Error('the server failed'), { status: 500 });
      }
      const reply = answer(path);
      await Promise.resolve();
      if (slow.has(path)) await slow.get(path);
      return reply;
    } finally {
      running -= 1;
    }
  };
  const made = [];
  const make = (entry) => {
    made.push(entry.id);
    return { el: { id: entry.id, kind: entry.kind, placement: entry.placement }, shape: { body: entry.body, bounds: entry.bounds, displays: [entry.display] } };
  };
  const wait = async (until) => {
    for (let n = 0; n < 2000 && !until(); n += 1) await new Promise((done) => setTimeout(done, 0));
    return until();
  };

  // The cells in groups, nearest the middle first.
  const groups = cellGroups(cells);
  check(groups.length === 3 && groups[0].length === 256 && groups[2].length === 600 - 512, 'the 600 cells come in groups of at most 256');
  check(new Set(groups.flat().map((c) => c.join(':'))).size === 600, 'every cell is in a group once');
  const middle = [14.5, 9.5];
  const away = (c) => Math.hypot(c[0] - middle[0], c[1] - middle[1]);
  check(Math.max(...groups[0].map(away)) <= Math.min(...groups[2].map(away)), 'the first group is the cells nearest the middle');
  check(cellGroups([]).length === 0, 'no cells, no groups');

  // Asking for a frame as often as things arrive, but a frame at most every 250 ms (a fake clock and timer).
  {
    let clock = 0;
    const timers = [];
    let ran = 0;
    const ask = paced(() => { ran += 1; }, 250, () => clock, (work, ms) => timers.push({ work, at: clock + ms }));
    ask();
    ask();
    ask();
    check(ran === 1 && timers.length === 1, 'the first ask runs at once, and the ones that follow soon after are one ask held back');
    clock = 100;
    ask();
    check(timers.length === 1, 'and more asks in the same wait add none');
    clock = 250;
    timers.shift().work();
    check(ran === 2, 'the held ask runs when the time is up, so the last one is not lost');
    clock = 600;
    ask();
    check(ran === 3 && timers.length === 0, 'an ask after a quiet spell runs at once');
    clock = 650;
    ask(true);
    check(ran === 4, 'an urgent ask is not held back');
  }

  // A whole load.
  let arrivals = 0;
  const whole = createWhole({ get: server, make, kindOf: () => undefined, changed: () => { arrivals += 1; } });
  await whole.load(BASE);
  check(whole.pieces.size === 40 && made.length === 40, `all 40 elements of the model become pieces (${whole.pieces.size}), each made once (${made.length})`);
  const figures = whole.stats();
  check(figures.settled && figures.failed === 0 && figures.error === null, 'the load ends settled with nothing failed');
  check(figures.cells === 40 && figures.groups === 1 && figures.groups_done === 1, `it read the ${figures.cells} occupied cells in ${figures.groups} group`);
  check(figures.displays_fetched === 38, `a display three elements share is fetched once: 38 of 40 (${figures.displays_fetched})`);
  const askedFor = asked.filter((path) => path.includes('/displays?')).flatMap((path) => path.split('=')[1].split(','));
  check(askedFor.length === 38 && new Set(askedFor).size === 38, 'and the server was asked for each display once');
  check(asked.filter((path) => path.includes('/displays?')).every((path) => path.split('=')[1].split(',').length <= 32), 'at most 32 to a request');
  check(figures.requests === asked.length && figures.requests === 1 + 1 + 2, `requests counted: ${figures.requests} (occupied, one group, two batches of displays)`);
  check(most <= 6, `never more than 6 requests at once (${most})`);
  check(arrivals > 0 && figures.first_piece !== null && figures.first_piece >= 0, 'it said when something arrived and when the first piece did');
  check(whole.box && whole.box.min[0] === 0 && whole.box.min[1] === 0 && whole.box.max[0] === 0 + (cells[39 * 15][0] + 1) * 5000, 'the occupied cells make a box in plan');
  let taken = whole.take();
  check(taken.dirty.length === 40 && taken.gone.length === 0, 'take gives the 40 new pieces');
  check(whole.take().dirty.length === 0, 'and gives them once');
  whole.giveBack(taken);
  check(whole.take().dirty.length === 40, 'a piece given back is given again');

  // The same model read again makes nothing again.
  made.length = 0;
  await whole.reload();
  check(made.length === 0 && whole.take().dirty.length === 0, 'reading every cell again changes nothing when nothing changed');
  check(whole.stats().reloads === 1 && whole.pieces.size === 40, 'and loses nothing');

  // One element moved: only it is made again; one deleted on the server: a reload drops it.
  model.set('E5', { ...model.get('E5'), listed: { ...model.get('E5').listed, placement: { x: 1, y: 2, z: 3 }, body: 'b-E5-new' } });
  made.length = 0;
  await whole.refresh(['E5']);
  taken = whole.take();
  check(made.length === 1 && made[0] === 'E5' && taken.dirty.join() === 'E5', 'a refresh of one element makes that piece and no other');
  check(whole.pieces.get('E5').el.placement.x === 1 && whole.pieces.get('E5').shape.body === 'b-E5-new', 'with what the server now says');
  await whole.refresh(['E5']);
  check(whole.take().dirty.length === 0, 'a refresh that finds the same makes nothing');
  model.delete('E9');
  await whole.reload();
  taken = whole.take();
  check(taken.gone.join() === 'E9' && !whole.pieces.has('E9') && whole.pieces.size === 39, 'a reload removes an element the server no longer has');
  await whole.refresh(['E10']);
  check(whole.take().dirty.length === 0, 'a refresh of an element that did not change makes nothing');
  await whole.refresh(['NOPE']);
  check(whole.stats().failed === 0 && whole.pieces.size === 39, 'a refresh of an element the server has none of is not a failure');
  const before = asked.length;
  await whole.refresh([...model.keys()].concat(Array.from({ length: 30 }, (_, n) => `X${n}`)));
  check(asked.slice(before).some((path) => path.includes('/cells?cells=')) && !asked.slice(before).some((path) => path.includes('/shape/')), 'a refresh of more than 24 elements reads the cells again instead');

  // A deletion while its refresh is on its way stays a deletion.
  let letGo;
  slow.set(`${BASE}/shape/E11?lod=0`, new Promise((done) => { letGo = done; }));
  const pending = whole.refresh(['E11']);
  whole.remove('E11');
  letGo();
  await pending;
  slow.clear();
  check(!whole.pieces.has('E11'), 'an element deleted while its refresh is on its way is not brought back');
  whole.take();

  // One display the server no longer has (the model was built again since the cells answer) costs that display only:
  // the elements of the others in its batch are made, and the ones it belonged to are asked for again, their cells
  // read once more for their new hashes, so a rebuild between the two answers loses nothing.
  lacking.add('d-E20');
  onMissing = () => {
    onMissing = () => {};
    lacking.delete('d-E20');
    model.set('E20', { ...model.get('E20'), listed: { ...model.get('E20').listed, displays: [{ lod: 0, deviation: 0, id: 'd-E20-rebuilt' }], body: 'b-E20-rebuilt' } });
  };
  await whole.load(BASE);
  const rebuilt = whole.stats();
  check(whole.pieces.size === model.size && whole.pieces.get('E20')?.shape.body === 'b-E20-rebuilt', 'an element whose display hash went stale is asked for again and comes with its new display');
  check(rebuilt.stale === 1 && rebuilt.failed === 0 && rebuilt.error === null, `and nothing failed: one stale display, none failed (${rebuilt.stale}, ${rebuilt.failed})`);
  check(asked.filter((path) => path.startsWith(`${BASE}/cells?cells=`)).length >= 2, 'it read the cells once more for the new hash');

  // A hash that stays missing (the element is bad on the server) is asked for a bounded number of times, then counted
  // failed and named; the others of its batch are held (a missing hash no longer fails its whole batch).
  lacking.add('d-E21');
  const before21 = asked.length;
  await whole.load(BASE);
  const lost = whole.stats();
  check(lost.failed === 1 && /E21/.test(lost.error) && lost.stale >= 1, `a display that stays missing is counted failed and named (${lost.failed}: ${lost.error})`);
  check(whole.pieces.size === model.size - 1 && !whole.pieces.has('E21') && whole.pieces.has('E20') && whole.pieces.has('E22'), 'and every other element of its batch is held');
  check(asked.slice(before21).filter((path) => path.startsWith(`${BASE}/cells?cells=`)).length <= 1 + 2, 'asked again a bounded number of times (the cells at most three times in all)');
  lacking.clear();
  await whole.reload();
  check(whole.pieces.size === model.size, 'a later reading, the display being there, brings them all');

  // A request that fails in a way that may pass is tried again after waits that double.
  {
    const waits = [];
    const wait = async (ms) => { waits.push(ms); };
    const patient = createWhole({ get: server, make, changed: () => {}, sleep: wait });
    broken.set(`${BASE}/cells/occupied`, 3);
    await patient.load(BASE);
    check(patient.pieces.size === model.size && patient.stats().error === null, 'a cells list that fails three times and then answers is read');
    check(waits.join() === '500,1000,2000' && patient.stats().retries === 3, `after waits that double: ${waits.join(', ')} ms`);
    waits.length = 0;
    broken.set(`${BASE}/cells/occupied`, 9);
    await patient.load(BASE);
    check(patient.pieces.size === 0 && /server failed/.test(patient.stats().error ?? '') && waits.length === 3, 'one that never answers is given up after the fourth try, with the error kept');
    broken.clear();
    // A refusal is not tried again.
    waits.length = 0;
    await patient.load(BASE);
    await patient.refresh(['NOPE']);
    check(waits.length === 0, 'a 404 is not tried again');
  }

  // A group of cells that fails for good is counted and shown, and the other groups are read all the same.
  // 260 more elements give the model 300 occupied cells: two groups.
  for (let n = 0; n < 260; n += 1) put(`G${n}`, cells[n * 2 + 1]);
  {
    const waits = [];
    const sturdy = createWhole({ get: server, make, changed: () => {}, sleep: async (ms) => { waits.push(ms); } });
    await sturdy.load(BASE);
    const all = sturdy.pieces.size;
    const groupsNow = cellGroups([...new Set([...model.values()].map(({ cell }) => cell.join(':')))].map((c) => c.split(':').map(Number)));
    check(groupsNow.length === 2 && all === model.size, `with ${model.size} elements the model is two groups of cells, all read (${all})`);
    const second = `${BASE}/cells?cells=${groupsNow[1].map(([x, y]) => `${x}:${y}`).join(',')}`;
    broken.set(second, 99);
    await sturdy.load(BASE);
    const partial = sturdy.stats();
    check(partial.groups_failed === 1 && partial.groups === 2 && partial.groups_done === 1 && /server failed/.test(partial.error), `a group that fails for good is counted and named, the other read (${partial.groups_failed} failed, ${partial.error})`);
    check(sturdy.pieces.size > 0 && sturdy.pieces.size < all, `and the elements of the other group are held (${sturdy.pieces.size} of ${all})`);
    check(waits.join() === '500,1000,2000', 'after the waits that double');
    check(partial.done !== null, 'and the load still ends');
    broken.delete(second);
    await sturdy.reload();
    check(sturdy.pieces.size === all && sturdy.stats().groups_failed === 0 && sturdy.stats().error === null, 'a reading again, the server answering, brings the group and forgets the failure');
    // A reading again that cannot read a group removes nothing it holds.
    broken.set(second, 99);
    await sturdy.reload();
    check(sturdy.pieces.size === all && sturdy.stats().groups_failed === 1, 'a reload that could not read a group removes none of the elements it holds');
    broken.clear();
  }
  for (let n = 0; n < 260; n += 1) model.delete(`G${n}`);

  // Letting the model go while it is being read drops what comes after.
  slow.set(`${BASE}/cells/occupied`, new Promise((done) => { letGo = done; }));
  const reading = whole.load(BASE);
  whole.clear();
  letGo();
  await reading;
  slow.clear();
  check(whole.pieces.size === 0 && !whole.settled, 'a model let go while it is being read stays let go');
  const dropped = whole.take();
  check(dropped.dirty.length === 0, 'and gives nothing new');

  // A request still in the queue dies with `clear()`, and one in flight is aborted: nothing more is asked of the server,
  // and what arrives late is not taken in. (A refresh of 12 elements is 12 requests: 6 in flight, 6 queued.)
  await whole.load(BASE);
  whole.take();
  const ids12 = ['E1', 'E2', 'E3', 'E4', 'E5', 'E6', 'E7', 'E8', 'E10', 'E12', 'E13', 'E14'];
  const holds = new Map();
  for (const id of ids12) slow.set(`${BASE}/shape/${id}?lod=0`, new Promise((done) => { holds.set(id, done); }));
  const shapesAsked = () => asked.filter((path) => path.includes('/shape/')).length;
  const shapesBefore = shapesAsked();
  signals.clear();
  const refreshing = whole.refresh(ids12);
  await wait(() => shapesAsked() - shapesBefore === 6);
  await new Promise((done) => setTimeout(done, 5));
  check(shapesAsked() - shapesBefore === 6, 'of 12 requests only 6 are asked of the server at once, the rest wait in the queue');
  const inFlight = ids12.map((id) => signals.get(`${BASE}/shape/${id}?lod=0`)?.at(-1)).filter(Boolean);
  check(inFlight.length === 6 && inFlight.every((signal) => !signal.aborted), 'the 6 in flight were handed an abort signal, not yet aborted');
  whole.clear();
  check(inFlight.every((signal) => signal.aborted), 'clear() aborts every request in flight');
  for (const done of holds.values()) done();
  await refreshing;
  await new Promise((done) => setTimeout(done, 5));
  check(shapesAsked() - shapesBefore === 6, `and the 6 that were queued are never asked of the server (${shapesAsked() - shapesBefore} asked)`);
  check(whole.pieces.size === 0 && whole.take().dirty.length === 0 && whole.stats().failed === 0, 'what arrives late is not taken in, and is not counted a failure');
  slow.clear();

  // The same when the model is let go while a load's own requests are queued: a model switch ends the old model's reading.
  {
    const groupsHeld = [];
    await whole.load(BASE);
    whole.take();
    for (const [n, id] of ids12.entries()) slow.set(`${BASE}/shape/${id}?lod=0`, new Promise((done) => { groupsHeld[n] = done; }));
    const before = shapesAsked();
    const refreshed = whole.refresh(ids12);
    await wait(() => shapesAsked() - before === 6);
    whole.load(BASE); // another model opened (here the same route): the old reading's queue is dropped
    for (const done of groupsHeld) done();
    await refreshed;
    await wait(() => whole.settled);
    check(shapesAsked() - before === 6, 'opening another model drops the old one\'s queued requests too');
    slow.clear();
  }

  // Leaving the 3D view stops the loading, and showing it again carries on.
  {
    let release;
    slow.set(`${BASE}/cells/occupied`, new Promise((done) => { release = done; }));
    const before = asked.length;
    const loading = whole.load(BASE);
    await wait(() => asked.length > before);
    const sent = signals.get(`${BASE}/cells/occupied`).at(-1);
    whole.pause();
    check(sent.aborted && whole.stats().paused && !whole.settled, 'pause() aborts the request in flight and says it is not settled');
    release();
    await loading;
    slow.clear();
    const afterPause = asked.length;
    await whole.refresh(['E5']);
    await new Promise((done) => setTimeout(done, 5));
    check(asked.length === afterPause && whole.pieces.size === 0, 'while paused nothing is asked for and nothing arrives');
    const resumed = whole.resume();
    await resumed;
    check(whole.pieces.size === model.size && whole.settled && !whole.stats().paused, `showing the view again reads the model (${whole.pieces.size} of ${model.size})`);
    check(whole.stats().error === null && whole.stats().done !== null, 'and the load ends as if it had not been stopped');

    // A pause with nothing in flight stops nothing: what was held stays, and resuming asks only for what was owed.
    whole.take();
    whole.pause();
    const quietAt = asked.length;
    model.set('E5', { ...model.get('E5'), listed: { ...model.get('E5').listed, body: 'b-E5-paused', placement: { x: 7, y: 8, z: 9 } } });
    await whole.refresh(['E5']);
    check(asked.length === quietAt && whole.pieces.size === model.size, 'a refresh asked for while paused waits, and what is held stays held');
    await whole.resume();
    check(whole.pieces.get('E5').shape.body === 'b-E5-paused', 'and is made when the view is shown again');
    // A reading again of a model held whole fetches no display it holds.
    const displaysBefore = asked.filter((path) => path.includes('/displays?')).length;
    await whole.reload();
    check(asked.filter((path) => path.includes('/displays?')).length === displaysBefore, 'a reading again does not fetch the displays of elements it holds unchanged');
  }

  // A reload that sees elements arrive meanwhile does not drop them: a refresh landed during it.
  await whole.load(BASE);
  whole.take();
  slow.set(`${BASE}/cells/occupied`, new Promise((done) => { letGo = done; }));
  const again = whole.reload();
  await new Promise((done) => setTimeout(done, 0)); // the server has been asked, and worked its answer out without N1
  put('N1', cells[3]);
  await whole.refresh(['N1']);
  letGo();
  await again;
  slow.clear();
  check(whole.pieces.has('N1'), 'an element that came by a refresh while every cell was being read again is kept');

  // Elements the page does not draw are left out and not held.
  const quiet = createWhole({ get: server, make: (entry) => (entry.id === 'E1' ? null : make(entry)), changed: () => {} });
  await quiet.load(BASE);
  check(!quiet.pieces.has('E1') && quiet.pieces.size === model.size - 1, 'an element `make` leaves out (null) is not a piece');
  return results;
}
// --- the whole model's checks, end ---

