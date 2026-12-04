// The 3D view's cell blocks (app/core/view3d/blocks.js, piece A128): every slot the store writes is in
// the 40 m block that holds its middle, and a block wholly outside what the camera sees is left out of
// the draw, so the library never looks at its items, while the list it draws keeps every other item in
// the same order. Run against the repository's three.js and the page's own view3d.js; no browser
// needed: the list the library would draw is made by its own `onBeforeRender`, as the renderer calls it.
// The pictures are compared in the two-browser test's section "The 3D view leaves out what the camera
// cannot see".
//
//   node check_view3d_cells.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const load = (path) => import(pathToFileURL(resolve(here, path)).href);
const THREE = await load('../../../../../design/vendor/three-0.170.0/build/three.module.min.js');
const { elementMeshes } = await load('../../../app/view3d.js');
const { createBlocks } = await load('../../../app/core/view3d/blocks.js');

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};

// --- What a model is made of here: boxes, wound outward, as the page's shapes come (plain lists) ---
const faces = [0, 3, 1, 0, 2, 3, 4, 7, 6, 4, 5, 7, 0, 5, 4, 0, 1, 5, 2, 7, 3, 2, 6, 7, 0, 6, 2, 0, 4, 6, 1, 7, 5, 1, 3, 7];
const corners = (w, d, h) => {
  const out = [];
  for (const z of [0, h]) for (const y of [0, d]) for (const x of [0, w]) out.push(x, y, z);
  return out;
};
const solid = (body, w, d, h) => ({
  body,
  bounds: { min: [0, 0, 0], max: [w, d, h] },
  displays: [{ mesh: { positions: corners(w, d, h), indices: [...faces] }, parts: [] }],
});
const piece = (id, kind, [x, y, z], shape) => ({ el: { id, kind, placement: { x, y, z } }, shape });
const paint = (colour) => new THREE.MeshLambertMaterial({ color: colour });
const view = () => elementMeshes(THREE, { wall: paint(0x888888), door: paint(0x2f6fb3), other: paint(0xc9c6bd) });

// A camera as the page makes it (45 degrees, 4 by 3), standing at `from` and looking at `to`, both in model mm (z up).
const cameraAt = (from, to, far = 500000) => {
  const camera = new THREE.PerspectiveCamera(45, 4 / 3, 100, far);
  camera.position.set(from[0], from[2], from[1]);
  camera.lookAt(to[0], to[2], to[1]);
  camera.updateMatrixWorld();
  return camera;
};

// The items the library would draw for `mesh` with `camera`, in the order it would draw them: its own
// onBeforeRender, as the renderer calls it before each frame, makes the list (the instance of each item).
// It reads the batched mesh's own list, which the library gives no public way to ask for: a library
// that renames it fails here, in words, never passes.
const drawList = (store, camera) => {
  store.group.updateMatrixWorld(true);
  const out = [];
  for (const mesh of store.group.children) {
    mesh.onBeforeRender({ coordinateSystem: camera.coordinateSystem }, null, camera, mesh.geometry, mesh.material);
    assert.ok(Number.isInteger(mesh._multiDrawCount) && mesh._indirectTexture?.image?.data, 'the batched mesh still keeps its draw list where this check reads it');
    const ids = mesh._indirectTexture.image.data;
    for (let i = 0; i < mesh._multiDrawCount; i += 1) out.push(`${mesh.material.uuid}:${ids[i]}`);
  }
  return out;
};
const slotKey = (slot) => `${slot.mesh.material.uuid}:${slot.instance}`;
const drawnAt = (store, id) => store.slots(id).map((slot) => slot.mesh.getVisibleAt(slot.instance));
const shown = (store, id) => drawnAt(store, id).every(Boolean);
const left = (store, id) => drawnAt(store, id).every((v) => !v);

// --- 1. The block a slot is in: the 40 m block that holds the middle of its box, counted from the model's zero ---
{
  const { store } = view();
  const cube = solid('cube', 1000, 1000, 1000);
  store.sync([
    piece('a', 'wall', [0, 0, 0], cube), // middle 0.5 m: the block at zero
    piece('b', 'wall', [39400, 0, 0], cube), // middle 39.9 m: still the first
    piece('c', 'wall', [39600, 0, 0], cube), // middle 40.1 m: the next one along x
    piece('d', 'wall', [-1000, 0, 0], cube), // middle -0.5 m: the one before zero
    piece('e', 'wall', [0, 45000, 0], cube), // along the model's y, which is three.js's z
    piece('f', 'wall', [0, 0, 50000], cube), // up, which is three.js's y
    piece('g', 'wall', [0, 0, 0], solid('long', 100000, 200, 3000)), // middle 50 m along x
  ]);
  const at = (id) => store.slots(id)[0].block;
  check('a slot at zero is in block 0,0,0', at('a') === '0,0,0', at('a'));
  check('one whose middle is 39.9 m along x is in the same block', at('b') === '0,0,0', at('b'));
  check('one whose middle is 40.1 m along x is in the next', at('c') === '1,0,0', at('c'));
  check('one whose middle is half a metre below zero is in the block before it', at('d') === '-1,0,0', at('d'));
  check("one 45 m along the model's y is a block along three.js's z", at('e') === '0,0,1', at('e'));
  check('one 50 m up is a block up', at('f') === '0,1,0', at('f'));
  check('a long wall is in the block that holds its middle', at('g') === '1,0,0', at('g'));
  const cells = store.inspect().cells;
  check('the store counts its blocks and their side', cells.blocks === 5 && cells.size === 40000 && cells.hidden === 0 && cells.slots_hidden === 0, JSON.stringify(cells));
}

// --- 2. Blocks behind, beside, above and beyond the camera are left out; the list keeps its order ---
// The camera stands at eye height at zero and looks along x. Each box is alone in its block.
const around = () => [
  piece('near', 'wall', [10000, -500, 0], solid('n', 1000, 1000, 3000)), // 10 m ahead: block 0,0,0
  piece('ahead', 'wall', [60000, -500, 0], solid('a', 1000, 1000, 3000)), // 60 m ahead: block 1,0,0
  piece('door', 'door', [61500, -150, 0], solid('d', 900, 300, 2100)), // beside it, another paint
  piece('behind', 'wall', [-60000, -500, 0], solid('b', 1000, 1000, 3000)), // block -2,0,0
  piece('left', 'wall', [5000, 60000, 0], solid('l', 1000, 1000, 3000)), // 60 m to one side: block 0,0,1
  piece('right', 'wall', [5000, -61000, 0], solid('r', 1000, 1000, 3000)), // 60 m to the other: block 0,0,-2
  piece('above', 'wall', [10000, -500, 50000], solid('u', 1000, 1000, 3000)), // 50 m up: block 0,1,0
  piece('beyond', 'wall', [600000, -500, 0], solid('f', 1000, 1000, 3000)), // past the far plane: block 15,0,0
  // A wall 100 m long across the view, 24.8 m behind the camera: its ball reaches 25 m ahead, so the
  // library's own test of each item keeps it in the list, though nothing of it can be seen.
  piece('long', 'wall', [-25000, -50000, 0], solid('w', 200, 100000, 3000)), // block -1,0,0
];
const eye = [0, 0, 1600];
const along = [1000, 0, 1600];
{
  const { store } = view();
  const pieces = around();
  store.sync(pieces);
  const camera = cameraAt(eye, along);
  const before = drawList(store, camera);
  const culled = store.cull(camera);
  const after = drawList(store, camera);
  const hidden = ['behind', 'left', 'right', 'above', 'beyond', 'long'];
  check('the camera sees the near box, the box ahead and the door', ['near', 'ahead', 'door'].every((id) => shown(store, id)), JSON.stringify(Object.fromEntries(pieces.map((p) => [p.el.id, drawnAt(store, p.el.id)]))));
  check('the boxes behind, beside, above and beyond it, and the long wall behind it, are left out', hidden.every((id) => left(store, id)), JSON.stringify(Object.fromEntries(hidden.map((id) => [id, drawnAt(store, id)]))));
  check('the cull says what it did: every slot was new, so each was looked at', culled.tested === 8 && culled.hidden === 6 && culled.changed === 6 && culled.walked === 9 && culled.reshaped === 0, JSON.stringify(culled));
  const cells = store.inspect().cells;
  check('and the store counts it', cells.blocks === 8 && cells.hidden === 6 && cells.slots_hidden === 6 && cells.culls === 1, JSON.stringify(cells));
  const longSlot = slotKey(store.slots('long')[0]);
  check("the library's own test of each item would draw the long wall behind the camera", before.includes(longSlot), JSON.stringify(before));
  check('it is not drawn once its block is left out: fewer items drawn', !after.includes(longSlot) && after.length === before.length - 1, `${before.length} before, ${after.length} after`);
  const leftOut = new Set(hidden.flatMap((id) => store.slots(id).map(slotKey)));
  check('every other item is drawn, in the same order: the same picture', JSON.stringify(after) === JSON.stringify(before.filter((item) => !leftOut.has(item))), `${JSON.stringify(before)} -> ${JSON.stringify(after)}`);
  check('the items drawn are the near box, the box ahead and the door', after.length === 3 && ['near', 'ahead', 'door'].every((id) => after.includes(slotKey(store.slots(id)[0]))), JSON.stringify(after));
  // The same again changes nothing.
  const again = store.cull(camera);
  check('a second cull with the camera where it was tests the blocks and looks at no slot', again.changed === 0 && again.hidden === 6 && again.walked === 0 && again.reshaped === 0, JSON.stringify(again));
  // Turned round, the camera sees what was behind it.
  const back = cameraAt(eye, [-1000, 0, 1600]);
  store.cull(back);
  check('turned round, the camera sees the box behind it and nothing ahead', shown(store, 'behind') && left(store, 'ahead') && left(store, 'near') && left(store, 'door'), JSON.stringify(Object.fromEntries(pieces.map((p) => [p.el.id, drawnAt(store, p.el.id)]))));
  check('and the long wall, now in front of it', shown(store, 'long'));
  // No camera: everything is drawn.
  const all = store.cull(null);
  check('a cull with no camera draws every block', pieces.every((p) => shown(store, p.el.id)) && all.hidden === 0 && store.inspect().cells.slots_hidden === 0, JSON.stringify(all));
  check('and the library draws what it drew before any cull', JSON.stringify(drawList(store, camera)) === JSON.stringify(before));
}

// --- 3. A block is left out only when its box, a metre larger all round, is outside: the card's rounding never shows ---
{
  // The camera at zero, at eye height, looking along x, sees 100 m: its far plane is square to x, so a box
  // `gap` beyond it, in the middle of the view, is outside by `gap` and by nothing else.
  const beyond = (gap) => {
    const { store } = view();
    store.sync([piece('box', 'wall', [100000 + gap, -500, 1100], solid('box', 1000, 1000, 1000))]);
    store.cull(cameraAt(eye, along, 100000));
    return left(store, 'box');
  };
  check('a box half a metre past the far plane is drawn (inside the metre)', !beyond(500));
  check('a box 0.9 m past it is drawn', !beyond(900));
  check('a box 1.1 m past it is left out', beyond(1100));
  check('a box 5 m past it is left out', beyond(5000));
  check('a box reaching over the far plane is drawn', !beyond(-500));
}

// --- 4. A slot written after a cull is drawn until the next cull, which then decides ---
{
  const { store } = view();
  const pieces = around();
  store.sync(pieces);
  const camera = cameraAt(eye, along);
  store.cull(camera);
  // The box behind moves a little, still behind: drawn until the next cull, then left out again.
  const moved = pieces.map((p) => (p.el.id === 'behind' ? { ...p, el: { ...p.el, placement: { x: -61000, y: -500, z: 0 } } } : p));
  store.sync(moved);
  check('a slot moved inside a block left out is drawn until the next cull', shown(store, 'behind'));
  check('its block counts no slot left out meanwhile', store.inspect().cells.slots_hidden === 5, JSON.stringify(store.inspect().cells));
  const next = store.cull(camera);
  check('and the next cull leaves it out again, though its block was already left out, looking only at that block', left(store, 'behind') && next.changed === 1 && next.walked === 1 && next.reshaped === 1, JSON.stringify(next));
  const still = store.cull(camera);
  check('the cull after that makes no block again and looks at no slot', still.reshaped === 0 && still.walked === 0 && still.changed === 0, JSON.stringify(still));
  // The box behind moves into view: drawn, and the next cull keeps it.
  const into = moved.map((p) => (p.el.id === 'behind' ? { ...p, el: { ...p.el, placement: { x: 30000, y: -500, z: 0 } } } : p));
  store.sync(into);
  check('a slot moved from a block left out into the view is drawn at once', shown(store, 'behind'));
  check('it is now in the block in view', store.slots('behind')[0].block === '0,0,0', store.slots('behind')[0].block);
  store.cull(camera);
  check('and stays drawn after the next cull', shown(store, 'behind'));
  check('the block it left has gone, holding nothing', store.inspect().cells.blocks === 7, JSON.stringify(store.inspect().cells));
  // A new element in a block left out: drawn until the next cull.
  store.sync([...into, piece('new', 'wall', [-62000, -500, 0], solid('b', 1000, 1000, 3000))]);
  check('a new slot in a place the camera cannot see is drawn until the next cull', shown(store, 'new'));
  store.cull(camera);
  check('and left out by it', left(store, 'new'));
  // An element dropped leaves its block; a slot given its instance number again starts drawn.
  store.sync(into);
  store.sync([...into, piece('again', 'wall', [-63000, -500, 0], solid('b', 1000, 1000, 3000))]);
  check('a slot that takes the number of one left out starts drawn', shown(store, 'again'));
}

// --- 5. A block's box follows its slots: one that reached into the view and left, or moved out, no longer holds it in ---
{
  const { store } = view();
  // In block 1,0,0 (40 to 80 m along x, 0 to 40 m to the side): a small box 35 m to the side at 41 m,
  // out of view (the view is 23 m to each side there), and a wall at 60 m from the middle of the view
  // 10 m to the side. The block's box reaches into the view, so the block is drawn.
  const small = piece('small', 'wall', [41000, 35000, 0], solid('s', 1000, 1000, 1000));
  const across = piece('across', 'wall', [60000, 0, 0], solid('x', 200, 10000, 3000));
  const camera = cameraAt(eye, along);
  store.sync([small, across]);
  check('both are in one block', store.slots('small')[0].block === store.slots('across')[0].block, `${store.slots('small')[0].block} ${store.slots('across')[0].block}`);
  store.cull(camera);
  check('a block with a slot in view is drawn, all of it', shown(store, 'small') && shown(store, 'across'));
  // The wall in view goes: the block's box is made again from what is left, and the block is left out.
  store.sync([small]);
  store.cull(camera);
  check("a block whose slot in view has gone is left out: its box is made again from what it holds", left(store, 'small'));
  // The same with a move inside the block: the wall in view moves out of view, still in the block.
  store.sync([small, across]);
  store.cull(camera);
  check('with the wall back the block is drawn again', shown(store, 'small'));
  store.sync([small, { ...across, el: { ...across.el, placement: { x: 41000, y: 29000, z: 0 } } }]);
  check('the wall moved out of view stays in the same block', store.slots('across')[0].block === store.slots('small')[0].block);
  store.cull(camera);
  check('and the block, nothing of it in view now, is left out', left(store, 'small') && left(store, 'across'));
}
{
  // A block's box made again holds the whole of each slot left in it, both its corners: a wall along x
  // from 41 m to 79 m, 25 m to the side, has its near end out of view and its far end in it; a column
  // 60 m high at 50 m has its foot in view and its head above it. Each is left alone in block 1,0,0 by
  // the box out of view going, and its block is still drawn.
  const camera = cameraAt(eye, along);
  const small = piece('small', 'wall', [41000, 35000, 0], solid('s', 1000, 1000, 1000));
  const alone = (part) => {
    const { store } = view();
    store.sync([small, part]);
    check(`the ${part.el.id} is in the small box's block`, store.slots(part.el.id)[0].block === store.slots('small')[0].block, store.slots(part.el.id)[0].block);
    store.cull(camera);
    store.sync([part]);
    const culled = store.cull(camera);
    return shown(store, part.el.id) && culled.reshaped === 1;
  };
  check('a wall whose far end only is in view is drawn after its block is made again', alone(piece('reach', 'wall', [41000, 25000, 0], solid('r', 38000, 1000, 3000))));
  check('a column whose foot only is in view is drawn after its block is made again', alone(piece('column', 'wall', [50000, 0, 0], solid('c', 1000, 1000, 60000))));
}

// --- 6. Batches let go and made again, and the origin taken again, keep the blocks right ---
{
  const { store } = view();
  const camera = cameraAt(eye, along);
  store.sync(around());
  store.cull(camera);
  // The only door goes: its paint's batch is let go, and so are its slots in the blocks.
  check('nine slots in eight blocks', store.inspect().cells.slots === 9 && store.inspect().cells.blocks === 8, JSON.stringify(store.inspect().cells));
  store.sync(around().filter((p) => p.el.id !== 'door'));
  check('a batch let go takes its slots out of the blocks', store.inspect().batches.length === 1 && store.inspect().cells.blocks === 8 && store.inspect().cells.slots === 8, JSON.stringify(store.inspect().cells));
  store.sync(around());
  store.cull(camera);
  check('a batch made again puts its slots in the blocks again, and they are drawn where seen', shown(store, 'door'));

  // A model 1.6 km from zero along x and along y (40 blocks, so each box is in a block of its own as at
  // zero): the store takes its origin at the model's middle, a whole number of metres (not of blocks
  // along x), and a block is still counted from the model's zero.
  const base = 1.6e6;
  const far = around().map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + base, y: p.el.placement.y + base } } }));
  const { store: away } = view();
  away.sync(far);
  const { origin } = away.inspect();
  check('far from zero the origin is not zero along x or y, nor a whole number of blocks along x', origin.x !== 0 && origin.y !== 0 && origin.x % 40000 !== 0, JSON.stringify(origin));
  check('a block is counted from the model\'s zero, not the origin', away.slots('ahead')[0].block === `${Math.floor((base + 60500) / 40000)},0,${base / 40000}`, away.slots('ahead')[0].block);
  const farEye = [base, base, 1600];
  away.cull(cameraAt(farEye, [base + 1000, base, 1600]));
  check('and the camera there sees what it sees at zero', ['near', 'ahead', 'door'].every((id) => shown(away, id)) && ['behind', 'left', 'right', 'above', 'beyond', 'long'].every((id) => left(away, id)));
  // The model moves 8 km (200 blocks): the origin is taken again, every slot written again, every block made again.
  away.sync(far.map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + 8e6 } } })));
  check('the origin is taken again', away.inspect().last.rebuilt === 1);
  check('every slot written again is drawn until the next cull, each in one block', away.inspect().cells.slots_hidden === 0 && away.inspect().cells.blocks === 8 && away.inspect().cells.slots === 9, JSON.stringify(away.inspect().cells));
  away.cull(cameraAt([base + 8e6, base, 1600], [base + 8e6 + 1000, base, 1600]));
  check('and the next cull leaves out what that camera cannot see', ['near', 'ahead', 'door'].every((id) => shown(away, id)) && ['behind', 'left', 'right', 'above', 'beyond', 'long'].every((id) => left(away, id)));
}

// --- 7. The blocks on their own: a slot that is not held, and a block's side ---
{
  const blocks = createBlocks(THREE, 10000);
  const mesh = { setVisibleAt() {}, getVisibleAt: () => true };
  blocks.leave(mesh, 3);
  blocks.forget(mesh);
  check('letting go of a slot or a mesh it never had is no fault', blocks.inspect().blocks === 0);
  const box = new THREE.Box3(new THREE.Vector3(9000, 0, 0), new THREE.Vector3(10500, 100, 100));
  blocks.place(mesh, 0, box, new THREE.Vector3(0, 0, 0));
  check('a block of another side counts in that side', blocks.blockOf(mesh, 0) === '0,0,0' && blocks.inspect().size === 10000);
  blocks.place(mesh, 0, box, new THREE.Vector3(1000, 0, 0));
  check("and from the model's zero: the group's position is added", blocks.blockOf(mesh, 0) === '1,0,0' && blocks.inspect().blocks === 1);
  check('a slot not held is in no block', blocks.blockOf(mesh, 1) === null && blocks.blockOf({}, 0) === null);
}

// --- 8. The step: the view asks it before each frame, and it culls the store with the frame's camera ---
{
  const { entries } = await load('../../../app/core/registry.js');
  await load('../../../app/core/view3d/steps/cells.js');
  const steps = entries('steps3d');
  check('the cells step registers itself with the 3D view', steps.length === 1 && steps[0].id === 'cells', JSON.stringify(steps.map((s) => s.id)));
  const { store } = view();
  store.sync(around());
  steps[0].step({ camera: cameraAt(eye, along), store });
  check('its step culls the store with the camera it is given', left(store, 'behind') && shown(store, 'ahead') && store.inspect().cells.culls === 1);
}

console.log(`check_view3d_cells: ${passed} checks ok`);
