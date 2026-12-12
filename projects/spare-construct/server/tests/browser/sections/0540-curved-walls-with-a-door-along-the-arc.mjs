console.log('\n   Curved walls, with a door along the arc');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a curved wall in the clear strip west of the building, inside the plan as it is
// zoomed to fit, with the wall tool's Shape set to an arc through three points: from (-1500, 1500)
// to (-1500, 5500) mm through (-1900, 3500) mm, so round a centre at (3300, 3500) mm, 5200 mm
// away (a 4000 mm chord bowed 400 mm: (2000^2 + 400^2) / 800), clockwise. Ben's page has it, drawn
// by its facets round the arc; Anna puts a door in it with the door tool at its middle, and Ben
// sees the door standing in the wall, square to the arc there. Both browsers build the wall and the
// door as the server does. Both pages open Level 1's plan first: the section before this one
// leaves them on Level 2's.
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await roofHome(anna);
await roofHome(ben);
const arcKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
// This section draws its walls one at a time: Chain, on by default (piece A243), is turned off.
await anna.evaluate(() => { window.spare.wallTool.chain = false; });
await anna.waitForSelector('#pv-side select[data-key="wall-shape"]');
await anna.locator('#pv-side select[data-key="wall-shape"]').selectOption('three');
await anna.waitForSelector('#hint:has-text("Curved wall")');
await anna.locator('#pv-side select[data-key="wall-type"]').selectOption({ label: 'Concrete 200' });
for (const [x, y] of [[-1500, 1500], [-1500, 5500], [-1900, 3500]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
await shot(anna, 'anna-curved-wall-drawn');
const arcWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.arc' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(arcWallOf, arcKnown);
const arcWall = await ben.evaluate(arcWallOf, arcKnown);
await anna.keyboard.press('Escape');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.recipe?.args?.layers, arcWall);
const arcCircle = await ben.evaluate((id) => {
  const args = window.spare.elements.get(id).el.recipe.args;
  const mm = (text) => Number(String(text).split(':').pop()) / 6400;
  return { cx: mm(args.centre[0]), cy: mm(args.centre[1]), r: mm(args.radius), turn: args.turn };
}, arcWall);
check(
  Math.abs(arcCircle.cx - 3300) < 1 && Math.abs(arcCircle.cy - 3500) < 1 && Math.abs(arcCircle.r - 5200) < 1 && arcCircle.turn === 'right',
  `Anna's curved wall is round (${arcCircle.cx}, ${arcCircle.cy}) mm, ${arcCircle.r} mm away, clockwise, and is in Ben's browser`,
);
// What a page draws of `id`: its outline's corners, each its distance from the arc's centre.
const arcRadii = (page, id) =>
  page.evaluate(
    ([id, c]) => {
      const polygon = document.querySelector(`g.element[data-id="${id}"] polygon.body`);
      if (!polygon) return null;
      return polygon
        .getAttribute('points')
        .trim()
        .split(/\s+/)
        .map((p) => p.split(',').map(Number))
        .map(([x, y]) => Math.hypot(x - c.cx, y - c.cy));
    },
    [id, arcCircle],
  );
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`), arcWall);
const arcDrawn = await arcRadii(ben, arcWall);
check(
  // The type is 225 mm thick about the arc: its faces 112.5 mm either side.
  arcDrawn.length > 20 && arcDrawn.every((r) => r > 5200 - 114 && r < 5200 + 114),
  `Ben's plan draws the wall round its arc, ${arcDrawn.length} corners each between its faces' radii`,
);

// The door tool: the click is the middle of the door, at the arc's middle. The tool finds the wall
// under the click among what Anna's own page holds, so her page has the wall, filled and built,
// before she clicks: both pages are loading Level 1 again after the switch from Level 2, and hers,
// busy drawing, can have the wall later than Ben's does.
await anna.waitForFunction((id) => {
  const piece = window.spare.elements.get(id);
  return Boolean(piece?.shape?.names?.length && piece.fill?.recipe?.args?.layers);
}, arcWall);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForSelector('#hint:has-text("Door:")');
const arcDoorClick = await onPlan(anna, -1900, 3500);
await anna.mouse.click(arcDoorClick.x, arcDoorClick.y);
const arcDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
// Her own page has the door first; if it never comes, what her page said is why.
await anna.waitForFunction(arcDoorOn, arcWall).catch(async () => {
  throw new Error(`FAILED: Anna's door is not in her page; it said: ${await anna.locator('#toast-m').textContent()}`);
});
await ben.waitForFunction(arcDoorOn, arcWall);
const arcDoor = await ben.evaluate(arcDoorOn, arcWall);
await anna.keyboard.press('Escape');
const arcAlong = await ben.evaluate((id) => window.spare.elements.get(id).el.props['@host.along'], arcDoor);
// The arc's middle is 5200 x atan(2000 / 4800) = 2053 mm along it; the door's near jamb half its
// 900 mm before that.
const arcAlongMm = Number(String(arcAlong).split(':').pop()) / 6400;
check(Math.abs(arcAlongMm - (2053 - 450)) < 20, `Anna's door is in Ben's browser, ${arcAlongMm} mm along the arc`);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`), arcDoor);
  // The door is straight: square to the arc at its middle, its corners within the wall's faces
  // and the 20 mm its jambs stand off the arc (900^2 / 8 / 5200).
  const radii = await arcRadii(page, arcDoor);
  check(radii.every((r) => r > 5200 - 113 - 25 && r < 5200 + 113 + 25), `the door stands in the curved wall, every corner of it, in ${name}'s plan`);
}
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  for (const id of [arcWall, arcDoor]) {
    await until(
      async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await page.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
      ([server, here]) => Boolean(server) && server === here,
      `${name}'s page builds ${id} as the server does`,
    );
  }
}
pass("the curved wall's and its door's bodies are the server's in both browsers");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length > 0) console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the curved wall's and its door's included, matches the server's`);
}
await shot(ben, 'ben-curved-wall');

