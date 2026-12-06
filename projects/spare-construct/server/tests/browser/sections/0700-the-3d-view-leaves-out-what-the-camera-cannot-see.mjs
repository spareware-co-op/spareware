console.log('\n   The 3D view leaves out what the camera cannot see');
// Covers: app/core/view3d/blocks.js app/core/view3d/steps/ app/core/view3d/store.js app/core/view3d/measure.js
//   app/core/viewport3d.js app/core/registry.js app/view3d.js
// Before each frame the 3D view leaves out of the draw every 40 m block of the model wholly outside what
// the camera sees (piece A128, core/view3d/blocks.js and steps/cells.js), and the picture stays the same.
// Ben draws walls far from the rest of the model, 300 m along x and 300 m along y on Level 1: one 10 m
// ahead of where Anna will stand, one 40 m behind her, one 60 m to each side, and one 100 m long across
// the view 25 m behind her, whose ball (the only test the library makes of each item) reaches past her
// into the view though nothing of it can be seen. Anna stands there at eye height looking along x, then
// turned round. Her frames are drawn with the step and with it swapped for one that leaves nothing out:
// the same pixels, and fewer items and triangles drawn with it. A step that fails leaves nothing out.
{
const vc = await signIn('anna');
const vcErrors = [];
vc.on('console', (message) => {
  if (message.type() === 'error' && /3D view/.test(message.text())) vcErrors.push(message.text());
});
const vcWalls = {
  'VC-AHEAD': [['310000', '298000'], ['310000', '302000']],
  'VC-BEHIND': [['260000', '298000'], ['260000', '302000']],
  'VC-LONG': [['275000', '250000'], ['275000', '350000']],
  'VC-SIDE-1': [['300000', '360000'], ['304000', '360000']],
  'VC-SIDE-2': [['300000', '240000'], ['304000', '240000']],
};
const vcIds = Object.keys(vcWalls);
const vcModels = [await vc.evaluate(() => window.spare.model?.id), await ben.evaluate(() => window.spare.model?.id)];
check(vcModels[0] && vcModels[0] === vcModels[1], `Anna's new page opens the model Ben has open (${vcModels.join(', ')})`);
await vc.click('#browser [data-act="go"][data-a="3d"]');
await vc.waitForSelector('#iso-canvas canvas');
await vc.waitForFunction(() => {
  const model = window.spare.three?.stats().feeders.model;
  return model?.settled && model.done !== null && model.elements > 0;
}, null, { timeout: 90000 });
// She turns the wheel over the view: it is hers now, so the view never fits the model by itself again and
// the camera stays where this section puts it.
await vc.locator('#iso-canvas canvas').hover();
await vc.mouse.wheel(0, -100);
await ben.evaluate((walls) => {
  for (const [element, [start, end]] of Object.entries(walls)) {
    window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level: '1', start, end, height: '2700 mm' });
  }
}, vcWalls);
await vc.waitForFunction((ids) => ids.every((id) => window.spare.three.store.has(id)), vcIds, { timeout: 30000 });
await ben.waitForFunction(() => window.spare.pending.length === 0);
// Nothing more comes for her view (the server's builds of the walls included): no feed for two seconds.
let vcFeeds = -1;
for (let tries = 0; tries < 30; tries += 1) {
  const now = await vc.evaluate(() => window.spare.three.stats().feeds);
  if (now === vcFeeds) break;
  vcFeeds = now;
  await vc.waitForTimeout(2000);
}

// A frame drawn after `act(arg)` (in Anna's page), once the view has stopped drawing, and what it drew:
// which walls are drawn (and W-101, of the rest of the model), what the view says of its blocks, the
// triangles the renderer counted, and the items the library listed for the batches the renderer drew
// (its own count of each batch's list). The canvas as her screen shows it is kept in her page, decoded,
// under `name`.
const vcFrame = async (name, act, arg) => {
  const before = await vc.evaluate(() => window.spare.three.stats().frames);
  await vc.evaluate(act, arg);
  await vc.waitForFunction((frames) => window.spare.three.stats().frames > frames, before);
  let frames = await vc.evaluate(() => window.spare.three.stats().frames);
  for (let tries = 0; tries < 50; tries += 1) {
    await vc.waitForTimeout(300);
    const now = await vc.evaluate(() => window.spare.three.stats().frames);
    if (now === frames) break;
    frames = now;
  }
  await vc.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await vc.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return vc.evaluate(async ({ name, data, ids }) => {
    const THREE = await import('three');
    const { camera, store } = window.spare.three;
    const stats = window.spare.three.stats();
    const frustum = new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
    let items = 0;
    for (const mesh of store.group.children) {
      if (mesh.visible && (!mesh.frustumCulled || frustum.intersectsObject(mesh))) items += mesh._multiDrawCount;
    }
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    window.__vcPixels ??= {};
    window.__vcPixels[name] = context.getImageData(0, 0, flat.width, flat.height);
    const drawnOf = (id) => store.slots(id).every((slot) => slot.mesh.getVisibleAt(slot.instance));
    return { items, triangles: stats.drawn.triangles, cells: stats.cells, shown: Object.fromEntries(ids.map((id) => [id, drawnOf(id)])) };
  }, { name, data: png, ids: [...vcIds, 'W-101'] });
};
// How many pixels of two frames differ, and whether the first has a wall in the middle of the view (its
// middle pixel apart from its background, inside its corner).
const vcApart = (one, two) =>
  vc.evaluate(({ one, two }) => {
    const a = window.__vcPixels[one];
    const b = window.__vcPixels[two];
    let differ = 0;
    for (let i = 0; i < a.data.length; i += 4) {
      if (a.data[i] !== b.data[i] || a.data[i + 1] !== b.data[i + 1] || a.data[i + 2] !== b.data[i + 2]) differ += 1;
    }
    const ref = (4 * a.width + 4) * 4;
    const middle = (Math.floor(a.height / 2) * a.width + Math.floor(a.width / 2)) * 4;
    const apart = [0, 1, 2].reduce((sum, k) => sum + Math.abs(a.data[middle + k] - a.data[ref + k]), 0) > 24;
    return { differ, pixels: a.width * a.height, wall: apart, sizes: a.data.length === b.data.length };
  }, { one, two });
// Anna stands 1.6 m above Level 1 at 300 m, 300 m and looks along x (`toward` 1) or back along it (-1).
const vcStand = async (toward) => {
  const THREE = await import('three');
  const { camera, store } = window.spare.three;
  const slot = store.slots('VC-AHEAD')[0];
  const box = new THREE.Box3();
  slot.mesh.getBoundingBoxAt(slot.geometry, box);
  const matrix = new THREE.Matrix4();
  slot.mesh.getMatrixAt(slot.instance, matrix);
  box.applyMatrix4(matrix);
  const eye = box.min.y + store.group.position.y + 1600;
  camera.position.set(300000, eye, 300000);
  camera.lookAt(300000 + toward * 1000, eye, 300000);
  window.spare.three.update();
};
// The cells step swapped for one that leaves nothing out (`all` true), or put back.
const vcSwap = async (all) => {
  const { entries, register } = await import('/core/registry.js');
  if (!window.__vcStep) {
    const cells = entries('steps3d').find((step) => step.id === 'cells');
    window.__vcStep = { id: cells.id, order: cells.order, step: cells.step };
  }
  register.steps3d(all ? { ...window.__vcStep, step: ({ store }) => store.cull(null) } : window.__vcStep);
  window.spare.three.update();
};

const vcCells = await vcFrame('cells', vcStand, 1);
const vcLeftOut = vcIds.filter((id) => id !== 'VC-AHEAD');
check(
  vcCells.shown['VC-AHEAD'] && vcLeftOut.every((id) => !vcCells.shown[id]) && !vcCells.shown['W-101'],
  `standing at 300 m, 300 m looking along x, Anna's view draws the wall ahead and leaves out the walls behind and beside her and the rest of the model, W-101 with it (${JSON.stringify(vcCells.shown)})`,
);
check(
  vcCells.cells.hidden > 0 && vcCells.cells.slots_hidden >= vcLeftOut.length + 1 && vcCells.cells.culls > 0,
  `the view says ${vcCells.cells.hidden} of its ${vcCells.cells.blocks} blocks and ${vcCells.cells.slots_hidden} of its ${vcCells.cells.slots} slots are left out`,
);
// The library's own test of each item keeps the long wall behind her: its ball reaches into the view.
const vcBall = await vc.evaluate(async () => {
  const THREE = await import('three');
  const { camera, store } = window.spare.three;
  return store.slots('VC-LONG').some((slot) => {
    const seen = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(slot.mesh.matrixWorld);
    const matrix = new THREE.Matrix4();
    slot.mesh.getMatrixAt(slot.instance, matrix);
    const ball = slot.mesh.getBoundingSphereAt(slot.geometry, new THREE.Sphere()).applyMatrix4(matrix);
    return new THREE.Frustum().setFromProjectionMatrix(seen).intersectsSphere(ball);
  });
});
check(vcBall, "the library's own test of each item would draw the long wall behind her: its ball reaches into the view");

// The same frame with the step swapped for one that leaves nothing out, then put back.
const vcAll = await vcFrame('all', vcSwap, true);
check(vcAll.cells.slots_hidden === 0 && Object.values(vcAll.shown).every(Boolean), 'with a step that leaves nothing out, every wall is drawn');
const vcSame = await vcApart('cells', 'all');
check(vcSame.wall && vcSame.sizes && vcSame.differ === 0, `and the picture is the same, pixel for pixel: ${vcSame.differ} of ${vcSame.pixels} pixels differ, the wall ahead in the middle of both`);
check(
  vcCells.items < vcAll.items && vcCells.triangles < vcAll.triangles,
  `with the step fewer are drawn: ${vcCells.items} items and ${vcCells.triangles} triangles, against ${vcAll.items} and ${vcAll.triangles} without it`,
);
const vcBack = await vcFrame('back', vcSwap, false);
check(
  JSON.stringify(vcBack.shown) === JSON.stringify(vcCells.shown) && (await vcApart('cells', 'back')).differ === 0 && vcBack.items === vcCells.items,
  'with the step back, the same walls are left out and the picture is the same',
);

// Turned round, she sees what was behind her, and what was ahead is left out; the picture is the same.
const vcTurned = await vcFrame('turned', vcStand, -1);
check(
  vcTurned.shown['VC-BEHIND'] && vcTurned.shown['VC-LONG'] && !vcTurned.shown['VC-AHEAD'] && !vcTurned.shown['VC-SIDE-1'] && !vcTurned.shown['VC-SIDE-2'],
  `turned round, the walls that were behind her are drawn and the one ahead is left out (${JSON.stringify(vcTurned.shown)})`,
);
await vcFrame('turned-all', vcSwap, true);
const vcTurnedSame = await vcApart('turned', 'turned-all');
check(vcTurnedSame.wall && vcTurnedSame.differ === 0, `and that picture is the same with a step that leaves nothing out (${vcTurnedSame.differ} pixels differ)`);
const vcTurnedBack = await vcFrame('turned-back', vcSwap, false);
check(vcErrors.length === 0 && vcTurnedBack.cells.slots_hidden === vcTurned.cells.slots_hidden, `with the step back the same are left out, and the view reported nothing wrong (${vcErrors.join('; ')})`);
// A step that fails leaves nothing out: the frame is drawn whole, the same picture, and the view says why.
const vcFailed = await vcFrame('failed', async () => {
  const { register } = await import('/core/registry.js');
  register.steps3d({ id: 'vc-fails', order: 20, step: () => { throw new Error('a step that fails'); } });
  window.spare.three.update();
});
check(
  vcFailed.cells.slots_hidden === 0 && Object.values(vcFailed.shown).every(Boolean) && (await vcApart('turned', 'failed')).differ === 0,
  'a step after the cells step that fails leaves nothing out: every wall is drawn, and the picture is the same',
);
check(vcErrors.length > 0 && vcErrors.every((error) => /could not leave out what the camera cannot see: Error: a step that fails/.test(error)), `and the view says why (${vcErrors[0]})`);

await ben.evaluate((ids) => {
  for (const element of ids) window.spare.edit('element.delete', { element });
}, vcIds);
await vc.waitForFunction((ids) => ids.every((id) => !window.spare.three.store.has(id)), vcIds, { timeout: 30000 });
pass('Ben deletes the walls, and they leave her view');
await vc.context().close();
}

