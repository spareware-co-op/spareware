console.log('\n   The whole model in 3D');
// Covers: app/core/view3d/ app/core/viewport3d.js app/view3d.js server/src/scene_cells.rs
//   server/src/scene_display.rs server/src/scene_displays.rs server/src/scene_occupied.rs
//   app/tools/project/levels.js crates/construct-levels/ crates/construct-api/src/cloud/levels.rs
//   crates/construct-regen/src/levels.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// The 3D view draws every level of the model, wherever it stands, not only the plan's level inside the
// plan's box (piece A118, core/view3d/feeders/model.js): the server's rows by cell and its displays by hash,
// each element at its level's height, fitted to the model, kept right from the log. A page that has never
// opened 3D opens it here, so the whole model comes as it does for a person; the plan's level stays the
// level feeder's (built here, ahead of the log) and an element changes hands without moving.
{
const wm = await signIn('anna');
const wmErrors = [];
wm.on('console', (message) => {
  if (message.type() === 'error' && /3D view/.test(message.text())) wmErrors.push(message.text());
});
const wmBase = await wm.evaluate(() => `/api/projects/${window.spare.project}/models/${window.spare.model.id}`);
const wmJson = (path) => wm.evaluate((url) => fetch(url).then((r) => r.json()), `${wmBase}/${path}`);
const wmStats = () => wm.evaluate(() => window.spare.three.stats());
const wmMine = () => wm.evaluate(() => window.spare.three?.stats().feeders.model ?? null);
const wmSettled = () =>
  wm.waitForFunction(() => {
    const model = window.spare.three?.stats().feeders.model;
    return model?.settled && model.elements > 0;
  }, null, { timeout: 90000 });
// Where element `id` is in the view: the lowest point of its box in the view's axes (y up, in mm), worked
// out from the batch, the item's matrix and the group's offset; null when the view does not hold it.
const wmWhere = (id) =>
  wm.evaluate(async (element) => {
    const THREE = await import('three');
    const { store } = window.spare.three;
    const slot = store.slots(element)[0];
    if (!slot) return null;
    const box = new THREE.Box3();
    slot.mesh.getBoundingBoxAt(slot.geometry, box);
    const matrix = new THREE.Matrix4();
    slot.mesh.getMatrixAt(slot.instance, matrix);
    box.applyMatrix4(matrix);
    const at = store.group.position;
    return { x: box.min.x + at.x, y: box.min.y + at.y, z: box.min.z + at.z };
  }, id);
const wmOwner = (id) => wm.evaluate((element) => window.spare.three.store.ownerOf(element), id);
// What the canvas shows that is not its background, as a box in pixels, once the view has stopped drawing.
const wmShown = async () => {
  let frames = (await wmStats()).frames;
  for (let tries = 0; tries < 50; tries += 1) {
    await wm.waitForTimeout(300);
    const now = (await wmStats()).frames;
    if (now === frames) break;
    frames = now;
  }
  await wm.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await wm.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return wm.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(0, 0, flat.width, flat.height);
    const edge = 4;
    const ref = (edge * flat.width + edge) * 4;
    const apart = (i) => Math.abs(pixels[i] - pixels[ref]) + Math.abs(pixels[i + 1] - pixels[ref + 1]) + Math.abs(pixels[i + 2] - pixels[ref + 2]) > 24;
    const found = { left: flat.width, right: -1, top: flat.height, bottom: -1, width: flat.width, height: flat.height };
    for (let y = edge; y < flat.height - edge; y += 1) {
      for (let x = edge; x < flat.width - edge; x += 1) {
        if (!apart((y * flat.width + x) * 4)) continue;
        found.left = Math.min(found.left, x);
        found.right = Math.max(found.right, x);
        found.top = Math.min(found.top, y);
        found.bottom = Math.max(found.bottom, y);
      }
    }
    return found;
  }, png);
};
const wmFramed = (shown) =>
  shown.right >= 0 && shown.left >= 8 && shown.top >= 8 && shown.right <= shown.width - 8 && shown.bottom <= shown.height - 8 &&
  Math.max((shown.right - shown.left) / shown.width, (shown.bottom - shown.top) / shown.height) >= 0.3;
const wmLevels = Object.fromEntries((await wmJson('levels')).map((level) => [level.id, Number(level.elevation.split(':').pop()) / 6400]));

// The whole model opens, from the first frame the view is shown.
await wm.click('#browser [data-act="go"][data-a="3d"]');
await wm.waitForSelector('#iso-canvas canvas');
await wmSettled();
const wmOpened = await wmMine();
check(wmOpened.failed === 0 && !wmOpened.error, `the 3D view opens the whole model: ${wmOpened.cells} cells in ${wmOpened.groups} groups, ${wmOpened.elements_listed} elements listed, ${wmOpened.displays_fetched} displays fetched in ${wmOpened.requests} requests, nothing failed`);
check(wmOpened.first_piece !== null && wmOpened.done !== null && wmOpened.first_piece <= wmOpened.done, `its first element was in ${Math.round(wmOpened.first_piece)} ms and the last in ${Math.round(wmOpened.done)} ms`);
check(wmOpened.displays_fetched <= wmOpened.elements_listed, 'and a display that elements share is fetched once');
// Everything the server lists is drawn, except what is not drawn in 3D: a room, a grid or reference plane, a
// workshop part, and what has no triangles.
const wmListed = await wm.evaluate(async (base) => {
  const { cells } = await (await fetch(`${base}/cells/occupied`)).json();
  const listed = [];
  for (let at = 0; at < cells.length; at += 256) {
    const group = cells.slice(at, at + 256).map(([x, y]) => `${x}:${y}`).join(',');
    listed.push(...(await (await fetch(`${base}/cells?cells=${group}`)).json()).elements);
  }
  return listed;
}, wmBase);
const wmAbsent = await wm.evaluate(async ({ listed, base }) => {
  const { late } = await import('/core/late.js');
  const { store } = window.spare.three;
  const absent = [];
  for (const element of listed) {
    if (store.has(element.id) || late.isRoom(element) || late.isDatum(element) || late.isWorkshop(element)) continue;
    const display = await (await fetch(`${base}/displays/${element.displays[0].id}`)).json();
    if (display.mesh?.indices?.length > 0) absent.push(`${element.id} (${element.kind})`);
  }
  return absent;
}, { listed: wmListed, base: wmBase });
check(wmListed.length >= 20 && wmAbsent.length === 0, `every one of the ${wmListed.length} elements the server lists is drawn, bar those that are not drawn in 3D${wmAbsent.length ? `; missing: ${wmAbsent.slice(0, 8).join(', ')}` : ''}`);
check(new Set(wmListed.map((element) => element.level)).size >= 2, 'on two levels or more');
check(wmErrors.length === 0, `and the view reported nothing wrong (${wmErrors.join('; ')})`);

// Each at its level's height; the plan's level is the level feeder's and the rest the model feeder's, and a
// level that is left changes hands without a wall moving.
const wmLow = (await wmWhere('W-101'))?.y;
const wmHigh = (await wmWhere('W-201'))?.y;
check(Math.abs(wmLow - wmLevels['1']) < 1 && Math.abs(wmHigh - wmLevels['2']) < 1 && wmHigh > wmLow, `W-101 stands at Level 1's height, ${wmLow} mm, and W-201 at Level 2's, ${wmHigh} mm`);
const wmHeld = [await wmOwner('W-101'), await wmOwner('W-201')];
check(wmHeld[0] === 'level' && wmHeld[1] === 'model', `with the plan on Level 1, its wall W-101 is held by the level (${wmHeld[0]}) and the wall above it, W-201, by the model (${wmHeld[1]})`);
const wmBefore = [await wmWhere('W-101'), await wmWhere('W-201')];
await wm.click('#browser [data-act="view"][data-a="l2"]');
await wm.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
await wm.click('#browser [data-act="go"][data-a="3d"]');
await wm.waitForFunction(() => window.spare.three.store.ownerOf('W-201') === 'level' && window.spare.three.store.ownerOf('W-101') === 'model');
const wmAfter = [await wmWhere('W-101'), await wmWhere('W-201')];
check(JSON.stringify(wmBefore) === JSON.stringify(wmAfter), 'with the plan on Level 2 the two have changed hands, and neither has moved');

// The view is fitted to the model: all of it in view, none cut off at an edge. Turned by the person it stays
// theirs; the button puts it back.
const wmFirst = await wmShown();
check(wmFramed(wmFirst), `the view is fitted to the whole model: it spans x ${wmFirst.left} to ${wmFirst.right} of ${wmFirst.width}, y ${wmFirst.top} to ${wmFirst.bottom} of ${wmFirst.height}, clear of the edges`);
await wm.locator('#iso-canvas canvas').hover();
await wm.mouse.wheel(0, -600);
const wmZoomed = await wmShown();
check(wmZoomed.right - wmZoomed.left > wmFirst.right - wmFirst.left + 40, 'a person who zooms in is not fitted again by what arrives');
await wm.click('#iso-fit');
const wmFitted = await wmShown();
check(wmFramed(wmFitted) && Math.abs(wmFitted.left - wmFirst.left) <= 12 && Math.abs(wmFitted.right - wmFirst.right) <= 12 && Math.abs(wmFitted.top - wmFirst.top) <= 12 && Math.abs(wmFitted.bottom - wmFirst.bottom) <= 12, '"Fit the model" puts it back as it was fitted');

// Another person's changes, on a level the plan does not show, arrive from the server's builds.
const wmCount = (await wmMine()).elements;
await ben.evaluate(() => window.spare.edit('wall.draw', { element: 'WM-1', type: 'wall-concrete-200', level: '2', start: ['41000', '41000'], end: ['45000', '41000'], height: '2700 mm' }));
await wm.waitForFunction(() => window.spare.three.store.has('WM-1') && window.spare.three.stats().feeders.model.settled, null, { timeout: 30000 });
const wmNew = await wmWhere('WM-1');
check(Math.abs(wmNew.y - wmLevels['2']) < 1 && Math.abs(wmNew.x - 41000) < 150, `Ben draws a wall on Level 2 at 41 m, and it is in Anna's 3D view at Level 2's height, ${wmNew.y} mm`);
check((await wmMine()).elements === wmCount + 1, 'the model feeder holds one element more');
await ben.evaluate(() => window.spare.edit('element.delete', { element: 'WM-1' }));
await wm.waitForFunction(() => !window.spare.three.store.has('WM-1'), null, { timeout: 30000 });
check((await wmMine()).elements === wmCount, 'Ben deletes it, and it leaves the view and the model feeder');

// A level moved moves what stands on it.
await ben.evaluate(() => {
  window.spare.edit('level.create', { level: 'WM-L', name: 'Mezzanine', elevation: '9000 mm' });
  window.spare.edit('wall.draw', { element: 'WM-2', type: 'wall-concrete-200', level: 'WM-L', start: ['41000', '45000'], end: ['45000', '45000'], height: '2700 mm' });
});
await wm.waitForFunction(() => window.spare.three.store.has('WM-2'), null, { timeout: 30000 });
check(Math.abs((await wmWhere('WM-2')).y - 9000) < 1, 'a wall on a new level stands at its height, 9000 mm');
await ben.evaluate(() => window.spare.edit('level.elevation', { level: 'WM-L', elevation: '9500 mm' }));
await wm.waitForFunction(async () => {
  const slot = window.spare.three.store.slots('WM-2')[0];
  const THREE = await import('three');
  const box = new THREE.Box3();
  slot.mesh.getBoundingBoxAt(slot.geometry, box);
  const matrix = new THREE.Matrix4();
  slot.mesh.getMatrixAt(slot.instance, matrix);
  box.applyMatrix4(matrix);
  return Math.abs(box.min.y + window.spare.three.store.group.position.y - 9500) < 1;
}, null, { timeout: 30000 });
pass('Ben moves that level to 9500 mm, and the wall on it follows');

// A model wider than the view used to see (500 m) is fitted whole and not cut off at its far end.
await ben.evaluate(() => window.spare.edit('wall.draw', { element: 'WM-FAR', type: 'wall-concrete-200', level: '2', start: ['600000', '0'], end: ['604000', '0'], height: '2700 mm' }));
await wm.waitForFunction(() => window.spare.three.store.has('WM-FAR'), null, { timeout: 30000 });
await wm.click('#iso-fit');
const wmWide = await wmShown();
const wmReach = await wm.evaluate(() => ({ far: window.spare.three.camera.far, near: window.spare.three.camera.near }));
check(wmFramed(wmWide) && (wmWide.right - wmWide.left) / wmWide.width > 0.5 && wmReach.far > 600000, `a model 600 m wide is fitted whole, its far wall in view (the far plane is ${Math.round(wmReach.far / 1000)} m, the near ${Math.round(wmReach.near / 1000)} m, it spans x ${wmWide.left} to ${wmWide.right} of ${wmWide.width})`);

await ben.evaluate(() => {
  window.spare.edit('element.delete', { element: 'WM-FAR' });
  window.spare.edit('element.delete', { element: 'WM-2' });
  window.spare.edit('level.delete', { level: 'WM-L' });
});
await wm.waitForFunction(() => !window.spare.three.store.has('WM-FAR') && !window.spare.three.store.has('WM-2'), null, { timeout: 30000 });
// The keeper's own checks, in the page against its own server.
const wmChecks = await wm.evaluate(
  `(async () => { const { createWhole, cellGroups, paced } = await import('/core/view3d/whole.js'); return (${wholeChecks.toString()})(createWhole, cellGroups, paced); })()`,
);
check(wmChecks.length > 25, `the whole model's own checks ran in the page (${wmChecks.length} of them)`);
for (const { ok, label } of wmChecks) check(ok, `the whole model: ${label}`);
check(wmErrors.length === 0, 'and nothing went wrong in the 3D view meanwhile');
await wm.context().close();
}

