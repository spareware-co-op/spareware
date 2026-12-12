console.log('\n   Walls joined at an angle with doors and windows');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
//   app/tools/architecture/family.js crates/construct-families/ crates/construct-api/src/cloud/families.rs
//   crates/construct-regen/src/families.rs library/ app/tools/project/warnings.js crates/construct-warnings/
//   crates/construct-api/src/cloud/warnings.rs app/core/shapes.js crates/construct-shapes/
//   crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws two walls at an angle in clear ground, the second from the end of the first and
// square to it, so they meet at a corner: the server joins them, each wall's filling naming the
// other, and both pages take it. She puts a door in the first wall with the door tool and lets
// go; Ben puts a window of the library in it with the family tool. The wall stays joined with both
// in it, the server warns of nothing about it, and every body each page built, the joined wall's
// with its openings included, is the server's. On the kernel's run each page builds the wall of
// its joined pieces, each cut round the openings, and draws its joined outline. Ben moves the door
// along the wall once Anna has let go of it, and a fresh load agrees. Nobody changes what the
// other touched in the last 30 s without the other letting go first.
await anna.keyboard.press('Escape');
await ben.keyboard.press('Escape');
// Both in Architecture, on the floor plan of Level 2: Level 1's plan, zoomed to fit, has no clear
// ground left for two walls by now, and Level 2's rooms have room in them. Both pages are in the
// Architecture discipline already (the sections before worked there); each opens Level 2's plan
// and its ribbon's Architecture tab.
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await page.waitForSelector('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
}
// What each page holds once a change of view has settled: the same set of pieces for three reads
// half a second apart.
const ajSettled = async (page, name) => {
  let last = '';
  let same = 0;
  for (let tries = 0; tries < 120 && same < 3; tries += 1) {
    const now = await page.evaluate(() => JSON.stringify([...window.spare.elements.keys()].sort()));
    same = now === last ? same + 1 : 0;
    last = now;
    await page.waitForTimeout(500);
  }
  check(same >= 3, `${name}'s page has settled on Level 2's pieces before the walls at an angle`);
  return JSON.parse(last);
};
const ajKnown = [...new Set([...(await ajSettled(anna, 'Anna')), ...(await ajSettled(ben, 'Ben'))])];
// Clear ground on Anna's plan: the first place on a 250 mm grid, inside the plan's view, where
// nothing that stands on the level comes within 500 mm of a rectangle 2700 by 2800 mm.
const ajSeek = await anna.evaluate(([w, h]) => {
  const svg = document.querySelector('#pv-canvas svg');
  const r = svg.getBoundingClientRect();
  const back = svg.getScreenCTM().inverse();
  const toModel = (x, y) => {
    const p = svg.createSVGPoint();
    p.x = x;
    p.y = y;
    const m = p.matrixTransform(back);
    return [m.x, m.y];
  };
  const [ax, ay] = toModel(r.left + 60, r.top + 60);
  const [bx, by] = toModel(r.right - 60, r.bottom - 60);
  const [x0, x1, y0, y1] = [Math.min(ax, bx), Math.max(ax, bx), Math.min(ay, by), Math.max(ay, by)];
  const standing = /^(wall\.|door\.|family\.|column|stair|railing|opening\.wall|block)/;
  const boxes = [];
  for (const g of document.querySelectorAll('#pv-canvas g.element[data-id]')) {
    const piece = window.spare.elements.get(g.getAttribute('data-id'));
    if (!standing.test(piece?.el?.recipe?.op ?? '')) continue;
    const s = g.getBoundingClientRect();
    if (s.width === 0 && s.height === 0) continue;
    const [px, py] = toModel(s.left, s.top);
    const [qx, qy] = toModel(s.right, s.bottom);
    boxes.push([Math.min(px, qx), Math.min(py, qy), Math.max(px, qx), Math.max(py, qy)]);
  }
  const clear = (sx, sy) =>
    boxes.every(([bx0, by0, bx1, by1]) => bx1 < sx - 500 || bx0 > sx + w + 500 || by1 < sy - 500 || by0 > sy + h + 500);
  for (let sy = Math.ceil(y0 / 250) * 250; sy + h <= y1; sy += 250) {
    for (let sx = Math.ceil(x0 / 250) * 250; sx + w <= x1; sx += 250) {
      if (clear(sx, sy)) return { at: [sx, sy] };
    }
  }
  return { at: null, view: [x0, x1, y0, y1].map(Math.round), standing: boxes.length };
}, [2700, 2800]);
check(ajSeek.at !== null, `there is clear ground on Anna's plan for two walls at an angle: ${JSON.stringify(ajSeek)}`);
const [ajX, ajY] = ajSeek.at;
// The first wall runs (2600, 1500), about 3002 mm at 30 degrees; the second (-750, 1300) from its
// end, about 1501 mm, square to it. A free click lands where the pointer is, and the increments
// would step those lines to whole angles: each point is clicked on a crossing of grid lines the
// server puts through it (a snap of its own), and the grid lines go once both walls are drawn.
const ajStart = [ajX + 100, ajY];
const ajCorner = [ajStart[0] + 2600, ajStart[1] + 1500];
const ajEnd = [ajCorner[0] - 750, ajCorner[1] + 1300];
const ajLength = Math.hypot(2600, 1500);
const ajPoint = (along) => [ajStart[0] + (2600 * along) / ajLength, ajStart[1] + (1500 * along) / ajLength];
const ajGrids = [
  ...[ajStart[0], ajCorner[0], ajEnd[0]].map((x, i) => [`G-ajx${i}`, `AJX${i}`, [x, ajY - 500], [x, ajY + 3300]]),
  ...[ajStart[1], ajCorner[1], ajEnd[1]].map((y, i) => [`G-ajy${i}`, `AJY${i}`, [ajX - 500, y], [ajX + 3200, y]]),
];
await anna.evaluate((grids) => {
  for (const [grid, name, [x0, y0], [x1, y1]] of grids) window.spare.edit('grid.create', { grid, name, x0: `${x0} mm`, y0: `${y0} mm`, x1: `${x1} mm`, y1: `${y1} mm` });
}, ajGrids);
for (const page of [anna, ben]) await page.waitForFunction(([grids]) => grids.every(([grid]) => document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), [ajGrids]);
await anna.waitForFunction(() => window.spare.pending.length === 0);
// A wall drawn by Anna from `from` to `to` with the wall tool, each point clicked as the pointer
// comes to its crossing (no Shift: Shift holds the next point square to the last); she lets go of
// the tool after it.
const ajDraw = async (from, to, known) => {
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend);
  const a = await onPlan(anna, ...from);
  const b = await onPlan(anna, ...to);
  for (const at of [a, b]) {
    await anna.mouse.move(at.x, at.y, { steps: 3 });
    await anna.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
    await anna.mouse.click(at.x, at.y);
  }
  await anna.keyboard.press('Escape');
  const want = [...from, ...to];
  const wall = await oeWallAlong(anna, 'Anna', known, want);
  check((await oeWallAlong(ben, 'Ben', known, want)) === wall, `the wall Anna drew from ${from.join(', ')} to ${to.join(', ')} is in Ben's page`);
  return wall;
};
const ajA = await ajDraw(ajStart, ajCorner, ajKnown);
const ajB = await ajDraw(ajCorner, ajEnd, [...ajKnown, ajA]);
await anna.evaluate((grids) => {
  for (const [grid] of grids) window.spare.edit('grid.delete', { grid });
}, ajGrids);
for (const page of [anna, ben]) await page.waitForFunction(([grids]) => grids.every(([grid]) => !document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), [ajGrids]);
const ajWith = async (id) => (await asAnna(`filled/${id}`)).recipe?.args?.joins?.with ?? [];
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the server joins the first wall to the second at their corner');
await mdUntil(() => ajWith(ajB), (with_) => with_.includes(ajA), 'and the second to the first');
await bothTake(ajA, await filledByServer(ajA), "both pages take the server's filling of the first wall, joined at the corner");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Anna's door, by the door tool: the click is the middle of the door, 900 mm along the wall.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForFunction(() => S.tool === 'door');
await mdClick(anna, ...ajPoint(900));
const ajDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(ajDoorOn, ajA);
const ajDoor = await ben.evaluate(ajDoorOn, ajA);
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const ajDrawn = (id) => Boolean(document.querySelector(`g.element[data-id="${id}"] polygon.body`));
await anna.waitForFunction(ajDrawn, ajDoor);
await ben.waitForFunction(ajDrawn, ajDoor);
pass("Anna's door is in the wall at an angle, in both pages");

// Ben's window of the library, by the family tool, 2000 mm along the wall, its sill 900 mm up.
await ben.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:family"]');
await ben.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
await ben.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Fixed window' });
await ben.waitForSelector('#pv-side select[data-key="family-type"] option', { state: 'attached' });
await ben.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '1200 x 1200' });
await ben.locator('#pv-side input[data-key="family-tool-up"]').fill('900 mm');
await ben.locator('#pv-side input[data-key="family-tool-up"]').press('Enter');
// Clicked with Ben's plan zoomed in about the point (a pixel 3 mm or less): on the plan fitted to the
// level the snaps' reach, from the wall under the pointer, takes in its middle 500 mm off.
const ajWindowMark = await cwClickZoomed(ajPoint(2000), ben);
const ajWindowOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === wall)?.el.id;
await anna.waitForFunction(ajWindowOn, ajA).catch(async (error) => {
  const said = await ben.evaluate(() => ({ tool: S.tool, notice: document.getElementById('toast-m')?.textContent ?? '', problem: document.querySelector('#pv-side [data-problem]')?.textContent ?? '', pending: window.spare.pending.map((e) => e.cmd) }));
  throw new Error(`FAILED: Ben's window is placed in the wall at an angle (${error.message.split(String.fromCharCode(10))[0]}; snap ${ajWindowMark}; Ben's page ${JSON.stringify(said)})`);
});
const ajWindow = await anna.evaluate(ajWindowOn, ajA);
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const ajParts = (id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await anna.waitForFunction(ajParts, ajWindow);
await ben.waitForFunction(ajParts, ajWindow);
pass("Ben's window is in the wall at an angle, in both pages");

// The wall stays joined with both in it, and the server warns of nothing about it.
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the wall at an angle with its door and window is still joined at the corner');
await bothTake(ajA, await filledByServer(ajA), "both pages take the server's filling of the wall with its door and window, joined");
const ajWarned = async () => (await serverWarnings()).filter((w) => w.elements.includes(ajA) || w.elements.includes(ajB) || w.kind === 'wall.unjoined_at_angle');
check((await ajWarned()).length === 0, `the server warns of nothing about the joined walls at an angle: ${JSON.stringify(await ajWarned())}`);
// On the kernel's run each page builds the wall of its joined pieces and draws its joined outline.
const ajJoinedShape = (page) =>
  page.evaluate((w) => {
    const piece = window.spare.elements.get(w);
    const joins = piece?.fill?.recipe?.args?.joins;
    const shown = piece?.shape?.displays?.[0];
    if (!joins?.layers || !shown) return 'not yet';
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    const outline = joins.outline.map(([x, y]) => [mm(x), mm(y)]);
    const close = shown.outline.length === outline.length && shown.outline.every(([x, y], i) => Math.abs(x - outline[i][0]) <= 1 && Math.abs(y - outline[i][1]) <= 1);
    return JSON.stringify({ parts: shown.parts.length, pieces: joins.layers.flat().length, close });
  }, ajA);
if (process.env.STACK_GEOMETRY === 'kernel') {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    await mdUntil(
      () => ajJoinedShape(page),
      (got) => got !== 'not yet' && JSON.parse(got).close && JSON.parse(got).parts === JSON.parse(got).pieces,
      `${name}'s page builds the wall at an angle of its joined pieces, its openings cut, and draws its joined outline`,
    );
  }
  pass('both pages build the joined wall at an angle piece by piece, its door and window cut, and draw its joined outline');
}
await mdBodiesMatch([ajA, ajB, ajDoor, ajWindow], 'at the joint at an angle');
await shot(anna, 'anna-angled-joined');

// Ben moves the door 300 mm back along the wall, once Anna holds nothing of it.
await ben.waitForFunction((id) => !window.spare.claims.has(id), ajDoor);
await ben.waitForFunction((id) => !window.spare.claims.has(id), ajA);
const ajAlong = (page, id) => page.evaluate((i) => window.spare.elements.get(i).el.props['@host.along'], id);
const ajAlongBefore = await ajAlong(ben, ajDoor);
const ajTail = await onPlan(ben, ...ajPoint(900));
const ajHead = await onPlan(ben, ...ajPoint(600));
await drag(ben, ajDoor, ajHead.x - ajTail.x, ajHead.y - ajTail.y);
await ben.mouse.up();
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.props['@host.along'] !== before, [ajDoor, ajAlongBefore]);
const ajMoved = (Number((await ajAlong(anna, ajDoor)).split(':').pop()) - Number(ajAlongBefore.split(':').pop())) / 6400;
check(Math.abs(ajMoved + 300) <= 100, `Ben moves the door ${ajMoved} mm along the joined wall at an angle, and Anna's page holds it`);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the wall is still joined at the corner with the door moved');
await mdBodiesMatch([ajA, ajB, ajDoor, ajWindow], 'after the door moved along the joined wall');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the joined wall at an angle's included, matches the server's`);
}
await shot(ben, 'ben-angled-joined');

// A fresh load agrees: the same joined wall, its door and its window, as the server builds them.
const ajFresh = await signIn('anna');
await ajFresh.click('#browser [data-act="view"][data-a="l2"]');
await ajFresh.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
await ajFresh.waitForFunction(ajParts, ajWindow);
await ajFresh.waitForFunction(ajDrawn, ajDoor);
for (const id of [ajA, ajDoor, ajWindow]) {
  await mdUntil(
    async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await ajFresh.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
    ([server, here]) => Boolean(server) && server === here,
    `a fresh load builds ${id} as the server does`,
  );
}
await ajFresh.waitForTimeout(1500);
const ajFreshMismatched = await ajFresh.evaluate(() => window.spare.mismatches);
if (ajFreshMismatched.length) console.log(`      bodies that differ on the fresh load's page: ${JSON.stringify(ajFreshMismatched).slice(0, 4000)}`);
check(ajFreshMismatched.length === 0, "a fresh load's bodies, the joined wall at an angle's included, match the server's");
await ajFresh.context().close();
pass('a fresh load builds the joined wall at an angle, its door and its window as the server does');

