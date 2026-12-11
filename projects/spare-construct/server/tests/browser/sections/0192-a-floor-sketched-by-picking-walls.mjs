console.log('\n   A floor sketched by picking walls');
// Covers: app/tools/architecture/sketch-mode.js app/tools/architecture/floor.js app/core/nav2d.js
//   crates/construct-shapes/src/pick.rs crates/construct-shapes/src/sketch.rs
//   crates/construct-slabs/src/lines.rs crates/construct-api/src/cloud/floors/lines.rs
//   crates/construct-regen/src/wall_plan.rs app/pkg/
// As the other program's 2027, read on 12 Dec 2026 (construct-standard 04, B and C): Anna draws four
// Concrete 200 walls round a room where 0190's floor stood, joined at their corners, their exteriors
// out. The floor tool opens with Pick Walls: hovering a wall names it in the status bar; a click on
// each wall, the last from outside, gives one line on the wall's interior core face (the wall is
// all core: 100 in from its line), trimmed and extended to meet the lines of the walls it joins:
// one closed loop, 2800 by 1600. The flip control puts a line on the wall's exterior face, its
// neighbours meeting it there; flipped back, the loop is as it was. Offset 50 with Extend Into Wall
// moves the next line picked 50 into the floor. Finish makes the floor, each side named by its
// line. Her undo takes the floor and then the four walls away, in both browsers.
const pwWalls = [
  ['W-pick-1', [7000, -2300], [10000, -2300]],
  ['W-pick-2', [10000, -2300], [10000, -500]],
  ['W-pick-3', [10000, -500], [7000, -500]],
  ['W-pick-4', [7000, -500], [7000, -2300]],
];
for (const [element, start, end] of pwWalls) {
  await anna.evaluate(
    (args) => window.spare.edit('wall.draw', args),
    { element, type: 'wall-concrete-200', level: '1', start: start.map(String), end: end.map(String), height: '2700 mm' },
  );
}
const pwJoined = (ids) => ids.every((id) => (window.spare.elements.get(id)?.fill?.recipe?.args?.joins?.with ?? []).length === 2);
for (const page of [anna, ben]) await page.waitForFunction(pwJoined, pwWalls.map(([id]) => id), { timeout: 20000 });
pass('Anna draws four Concrete 200 walls round a room, joined at their corners, in both browsers');

// The sketch's lines as drawn, in millimetres, each its two ends in order, sorted.
const pwLines = (page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('#pv-canvas [data-sketch-line]')]
      .map((line) => {
        const [a, b] = line.getAttribute('d').slice(1).split('L').map((p) => p.split(',').map(Number));
        return JSON.stringify([a, b].sort((p, q) => p[0] - q[0] || p[1] - q[1]));
      })
      .sort(),
  );
const pwLoop = (y0, y1 = -600) =>
  [
    [[7100, y0], [9900, y0]],
    [[9900, y0], [9900, y1]],
    [[7100, y1], [9900, y1]],
    [[7100, y0], [7100, y1]],
  ]
    .map((line) => JSON.stringify(line.sort((p, q) => p[0] - q[0] || p[1] - q[1])))
    .sort();
const pwPick = async (x, y) => {
  const at = await onPlan(anna, x, y);
  await anna.mouse.move(at.x, at.y);
  await anna.mouse.click(at.x, at.y);
};

await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await hintIs(anna, 'Pick walls to create lines.');
const pwOver = await onPlan(anna, 8500, -2280);
await anna.mouse.move(pwOver.x, pwOver.y);
await anna.waitForFunction(() => /^Walls : .*Concrete 200/.test(document.querySelector('#hint')?.textContent ?? ''));
pass('hovering a wall with Pick Walls names it in the status bar');
await pwPick(8500, -2280);
await pwPick(9980, -1400);
await pwPick(8500, -520);
await pwPick(6960, -1400); // from outside: the line is still on its interior side
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 4);
check(
  JSON.stringify(await pwLines(anna)) === JSON.stringify(pwLoop(-2200)),
  "each wall picked gives one line on its interior core face, trimmed to meet its neighbours': one loop, 2800 by 1600",
);
await shot(anna, 'anna-pick-walls');

const pwFirst = await anna.evaluate(() =>
  [...document.querySelectorAll('#pv-canvas [data-sketch-line]')].find((line) => line.getAttribute('d').includes(',-2200L') && line.getAttribute('d').endsWith(',-2200'))
    ?.dataset.sketchLine,
);
await anna.locator(`#pv-canvas [data-sketch-flip="${pwFirst}"]`).hover();
await hintIs(anna, 'Flip');
await anna.locator(`#pv-canvas [data-sketch-flip="${pwFirst}"]`).click();
await anna.waitForFunction(() => [...document.querySelectorAll('#pv-canvas [data-sketch-line]')].some((line) => line.getAttribute('d').includes(',-2400')));
check(
  JSON.stringify(await pwLines(anna)) === JSON.stringify(pwLoop(-2400)),
  "the flip control puts the first wall's line on its exterior face, and its neighbours' lines meet it there",
);
await anna.locator(`#pv-canvas [data-sketch-flip="${pwFirst}"]`).click();
await anna.waitForFunction(() => ![...document.querySelectorAll('#pv-canvas [data-sketch-line]')].some((line) => line.getAttribute('d').includes(',-2400')));
check(JSON.stringify(await pwLines(anna)) === JSON.stringify(pwLoop(-2200)), 'flipped back, the loop is as it was');

const pwKnown = await ben.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'floor').map((p) => p.el.id));
await anna.click('#ribbon [data-act="stacksketchfinish"]');
await anna.waitForFunction(() => S.tool === 'select');
const pwFloorOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.kind === 'floor' && !known.includes(p.el.id) && p.fill?.recipe?.args?.loops)?.el.id;
await ben.waitForFunction(pwFloorOf, pwKnown);
const pwFloor = await ben.evaluate(pwFloorOf, pwKnown);
const pwSides = await ben.evaluate((id) => {
  const [outer] = window.spare.elements.get(id).fill.recipe.args.loops;
  return outer.map((corner) => [corner.id, corner.at.map((v) => v / 6400)]);
}, pwFloor);
check(
  pwKnown.length === 0 &&
    pwSides.length === 4 &&
    pwSides.every(([id]) => /^sk-/.test(id)) &&
    JSON.stringify(pwSides.map(([, at]) => at).sort()) === JSON.stringify([[7100, -2200], [7100, -600], [9900, -2200], [9900, -600]].sort()),
  "Finish makes the floor on the walls' core faces, in Ben's browser too, each side named by its line",
);

// Offset into the floor: 50 with Extend Into Wall, on one wall picked again in a new sketch.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await hintIs(anna, 'Pick walls to create lines.');
await anna.locator('#ribbon input[data-chg="sketchoffset"]').fill('50');
await anna.locator('#ribbon input[data-chg="sketchoffset"]').press('Tab');
await pwPick(8500, -2280);
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 1);
check(
  JSON.stringify(await pwLines(anna)) === JSON.stringify([JSON.stringify([[7000, -2150], [10000, -2150]])]),
  'Offset 50 puts the next line picked 50 into the floor from the core face',
);
await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="yes"]');
await anna.waitForFunction(() => S.tool === 'select');

// Her undo: the floor, then each wall.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !window.spare.elements.has(id), pwFloor);
for (let i = 0; i < pwWalls.length; i += 1) {
  await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw' && window.spare.pending.length === 0);
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
}
for (const page of [anna, ben]) {
  await page.waitForFunction((ids) => ids.every((id) => !window.spare.elements.has(id)) && window.spare.pending.length === 0, pwWalls.map(([id]) => id));
}
pass('her undo takes the floor and the four walls away, in both browsers');
