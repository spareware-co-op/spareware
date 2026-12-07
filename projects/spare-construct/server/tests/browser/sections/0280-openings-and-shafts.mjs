console.log('\n   Openings and shafts');
// Covers: app/tools/architecture/opening.js crates/construct-openings/
//   crates/construct-api/src/cloud/openings.rs crates/construct-regen/src/voids.rs
//   app/tools/architecture/floor.js crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of her own below the building and cuts an opening in it from the opening tool;
// Ben sees the opening, and the wall cut for it where this run's geometry cuts. She draws a floor
// above the building, with an opening in it; Ben, after clicking off whatever he had, makes a shaft
// through it from the shaft tool, and Anna's browser draws the floor with the shaft's hole and
// reads its area, which has dropped by exactly the shaft's. She deletes the shaft and undoes the
// delete; a position beside the wall's end is refused in words under the field; Ben resizes the
// opening once she has let go of it; a fresh load agrees. Nobody changes what the other touched in
// the last 30 s without the other letting go first, and an undo claims the element it writes too.
const opKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
// The wall is 4000 mm long exactly (an opening 4000 mm along it lies wholly past its end, below): a
// free click lands where the pointer is, or on whatever snap is in reach, so each end is clicked on
// a crossing of grid lines the server puts there, and the grid lines go once the wall is drawn.
const opWallGrids = [
  ['G-opw0', 'OPW0', [7000, 8000], [7000, 10000]],
  ['G-opw1', 'OPW1', [11000, 8000], [11000, 10000]],
  ['G-opw2', 'OPW2', [6000, 9000], [12000, 9000]],
];
await anna.evaluate((grids) => {
  for (const [grid, name, [x0, y0], [x1, y1]] of grids) window.spare.edit('grid.create', { grid, name, x0: `${x0} mm`, y0: `${y0} mm`, x1: `${x1} mm`, y1: `${y1} mm` });
}, opWallGrids);
for (const page of [anna, ben]) await page.waitForFunction((grids) => grids.every(([grid]) => document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), opWallGrids);
await anna.waitForFunction(() => window.spare.pending.length === 0);
const opWallFrom = await onPlan(anna, 7000, 9000);
const opWallTo = await onPlan(anna, 11000, 9000);
for (const at of [opWallFrom, opWallTo]) {
  await anna.mouse.move(at.x, at.y, { steps: 3 });
  await anna.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
  await anna.mouse.click(at.x, at.y);
}
const opWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(opWallOf, opKnown);
const opWall = await ben.evaluate(opWallOf, opKnown);
await anna.keyboard.press('Escape');
await anna.evaluate((grids) => {
  for (const [grid] of grids) window.spare.edit('grid.delete', { grid });
}, opWallGrids);
for (const page of [anna, ben]) await page.waitForFunction((grids) => grids.every(([grid]) => !document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), opWallGrids);
pass("Anna's wall for the opening appears in Ben's browser");

// The opening tool: its size is typed in the palette, and the click is the middle of the opening.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:opening"]');
const opWidthField = '#pv-side input[data-key="opening-tool-width"]';
await anna.waitForSelector(opWidthField);
check(
  (await anna.locator(opWidthField).inputValue()) === '1000 mm' &&
    (await anna.locator('#pv-side input[data-key="opening-tool-sill"]').inputValue()) === '900 mm',
  "the opening tool's palette offers a width, a height and a sill height",
);
await anna.locator(opWidthField).fill('1200 mm');
await anna.locator(opWidthField).press('Enter');
const opWallBox = await box(anna, opWall);
await anna.mouse.click(opWallBox.x + opWallBox.width * 0.3, opWallBox.y + opWallBox.height / 2 - 1);
const opOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'opening.wall' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(opOn, opWall);
const opId = await ben.evaluate(opOn, opWall);
await anna.keyboard.press('Escape');
const opRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, opId);
check(
  opRecord.kind === 'opening' &&
    opRecord.props['@category'] === '1600' &&
    opRecord.references[0].kind === 'face' &&
    /^length:q0:/.test(opRecord.props['@host.along']) &&
    opRecord.props['@host.up'] === `length:q0:${900 * 6400}` &&
    opRecord.recipe.args.width === `length:q0:${1200 * 6400}`,
  "the opening Anna cuts is in Ben's browser: in the openings category, hosted on a named face of her wall, 1200 wide with its sill at 900",
);
const opDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] .body.opening`);
await ben.waitForFunction(opDrawn, opId);
await anna.waitForFunction(opDrawn, opId);
pass("and both browsers draw it where it opens through the wall");
if (process.env.STACK_GEOMETRY === 'kernel') {
  const opCut = (names) => names.some((n) => n.role === `tool(${opId}).head`);
  await until(async () => (await asAnna(`shape/${opWall}`)).built.result.shape?.names ?? [], opCut, 'the server cuts the wall for the opening');
  await ben.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [opWall, opId],
  );
  pass("the opening cuts the wall, on the server and as Ben's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the wall's cut)");
}
await shot(ben, 'ben-opening');

// A floor of Anna's, above the building, drawn from the floor tool as in the floors section, with an
// opening in it from the floor opening tool: two corners inside the floor.
// The floor, its opening and the shaft are measured exactly (9.00, 8.50 and 7.86 m²), and a free
// click lands where the pointer is: each corner is clicked on a crossing of grid lines the server
// puts through them, a snap of its own, as an architect would; the grid lines go once the shaft is made.
const opXs = [500, 1000, 2000, 3500, 4300, 5500];
const opYs = [-2200, -2000, -1900, -1500, -1100, -400];
const opGrids = [
  ...opXs.map((x, i) => [`G-opx${i}`, `OPX${i}`, [x, -2600], [x, 0]]),
  ...opYs.map((y, i) => [`G-opy${i}`, `OPY${i}`, [0, y], [6000, y]]),
];
const opGridShown = (grids) => grids.every(([grid]) => document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`));
await anna.evaluate((grids) => {
  for (const [grid, name, [x0, y0], [x1, y1]] of grids) window.spare.edit('grid.create', { grid, name, x0: `${x0} mm`, y0: `${y0} mm`, x1: `${x1} mm`, y1: `${y1} mm` });
}, opGrids);
for (const page of [anna, ben]) await page.waitForFunction(opGridShown, opGrids);
await anna.waitForFunction(() => window.spare.pending.length === 0);
// The opening and the shaft are small beside the floor: at the plan's zoom the floor's own edge is
// within a snap's reach of their corners, and the snaps take the hovered floor's points first. So
// each person zooms in about the outline with the wheel, as an architect does to draw a small thing,
// until a pixel is 3 mm or less (a snap's reach, 10 pixels, is then well inside the 100 mm between
// crossings), and zooms back out by as many notches once it is drawn.
const opPixel = (page) => page.evaluate(() => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a));
// First a middle drag brings the outline's middle to the middle of the plan pane (so zooming about
// it keeps every corner on the plan), then the wheel zooms about it; afterwards the same notches out
// and the drag back put the view where it was.
const opMiddleDrag = async (page, from, to) => {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down({ button: 'middle' });
  await page.mouse.move(to.x, to.y, { steps: 8 });
  await page.mouse.up({ button: 'middle' });
};
const opZoomIn = async (page, [x, y]) => {
  // Off the field typed in last (the shaft's offset), as a person's move to the plan is: a middle
  // press must not reach a field.
  await page.evaluate(() => document.activeElement?.blur());
  const pane = await page.locator('#pv-canvas').boundingBox();
  const middle = { x: pane.x + pane.width / 2, y: pane.y + pane.height / 2 };
  const from = await onPlan(page, x, y);
  await opMiddleDrag(page, from, middle);
  const at = await onPlan(page, x, y);
  await page.mouse.move(at.x, at.y);
  let notches = 0;
  while ((await opPixel(page)) > 3 && notches < 40) {
    const was = await opPixel(page);
    await page.mouse.wheel(0, -100);
    await page.waitForFunction((before) => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a) < before, was);
    notches += 1;
  }
  return { at, from, notches };
};
const opZoomOut = async (page, { at, from, notches }) => {
  await page.mouse.move(at.x, at.y);
  for (let i = 0; i < notches; i += 1) {
    const was = await opPixel(page);
    await page.mouse.wheel(0, 100);
    await page.waitForFunction((before) => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a) > before, was);
  }
  await opMiddleDrag(page, at, from);
};
const opFloorTypeField = '#pv-side select[data-key="floor-type"]';
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await anna.waitForSelector(`${opFloorTypeField} option[value="floor-concrete-150-screed-50"]`, { state: 'attached' });
await anna.locator(opFloorTypeField).selectOption({ label: 'Concrete 150, 50 screed' });
const opClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.move(at.x, at.y, { steps: 3 });
    // The page marks the snap as the pointer comes; wait a moment for it before the click.
    await page.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
    opMarks.push(
      await page.evaluate(([px, py]) => {
        const mark = document.querySelector('#pv-canvas g.snap-mark')?.dataset.at ?? 'none';
        const under = document.elementFromPoint(px, py);
        const what = under ? `${under.tagName.toLowerCase()}${under.id ? `#${under.id}` : ''}.${under.getAttribute('class') ?? ''}` : 'nothing';
        return `${mark} (under the pointer: ${what})`;
      }, [at.x, at.y]),
    );
    await page.mouse.click(at.x, at.y);
  }
};
// The snap marked at each corner clicked, said if an outline is not made.
const opMarks = [];
const opSay = async (what, page = anna, who = 'Anna') => {
  const toast = await page.evaluate(() => document.getElementById('toast-m')?.textContent ?? '');
  const tool = await page.evaluate(() => `${S.tool}, pixel ${(1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a)).toFixed(2)} mm`);
  return `${what}: the snaps marked at the corners were ${opMarks.join('; ')}; ${who}'s page (tool ${tool}) last said "${toast}"`;
};
const opFloorEdge = [[500, -2200], [5500, -2200], [5500, -400], [500, -400]];
await opClicks(anna, [...opFloorEdge, opFloorEdge[0]]);
await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
await anna.keyboard.press('Enter');
const opFloorOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'floor')?.el.id;
await ben.waitForFunction(opFloorOf);
const opFloor = await ben.evaluate(opFloorOf);
const opFloorDrawn = ([id, count]) => document.querySelector(`g.element[data-id="${id}"] path.floor[data-holes="${count}"]`);
const opFloorHoles = (page, count) => page.waitForFunction(opFloorDrawn, [opFloor, count]);
await anna.keyboard.press('Escape');
const opAreaShown = async () => (await asAnna(`parameters/${opFloor}`)).parameters.find((p) => p.id === 'floor.area')?.shown;
await until(opAreaShown, (shown) => shown === '9.00 m²', 'the server works out the area of the floor, 9 m2');
pass("Anna's floor, 5 m by 1.8 m, is in the plan with its area, 9.00 m²");

await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor-opening"]');
await anna.waitForSelector('#pv-side [data-opening-sketch="empty"]');
const opNearOpening = await opZoomIn(anna, [1500, -1750]);
await opClicks(anna, [[1000, -2000], [2000, -1500]]);
const opFloorOpening = () => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'opening.floor')?.el.id;
await ben.waitForFunction(opFloorOpening).catch(async () => check(false, await opSay('no floor opening was made')));
await anna.keyboard.press('Escape');
await opZoomOut(anna, opNearOpening);
await opFloorHoles(ben, 1);
await opFloorHoles(anna, 1);
await until(opAreaShown, (shown) => shown === '8.50 m²', 'the floor reads its area after the opening');
pass("Anna's opening in the floor is a hole in it in both browsers, and the floor's area is 8.50 m²");
await shot(anna, 'anna-floor-opening');

// Ben clicks off whatever he had and makes a shaft through the floor from the shaft tool; Anna has
// the floor picked, and her palette's area drops by exactly the shaft's 0.64 m².
const opFloorAt = await onPlan(anna, 4800, -1000);
await anna.mouse.click(opFloorAt.x, opFloorAt.y);
const opAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="floor.area"]')?.textContent === shown;
await anna.waitForFunction(opAreaIs, '8.50 m²');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:shaft"]');
const opStartField = '#pv-side select[data-key="shaft-tool-level"]';
await ben.waitForSelector(`${opStartField} option[value="2"]`, { state: 'attached' });
check(
  (await ben.locator(opStartField).inputValue()) === '1' &&
    (await ben.locator('#pv-side select[data-key="shaft-tool-top"]').inputValue()) === '2',
  "the shaft tool offers the plan's level to start on and the level above to end on",
);
await ben.locator('#pv-side input[data-key="shaft-tool-offset"]').fill('-500 mm');
await ben.locator('#pv-side input[data-key="shaft-tool-offset"]').press('Enter');
const opNearShaft = await opZoomIn(ben, [3900, -1500]);
opMarks.length = 0;
await opClicks(ben, [[3500, -1900], [4300, -1100]]);
const opShaftOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'shaft')?.el.id;
await anna.waitForFunction(opShaftOf).catch(async () => check(false, await opSay('no shaft was made', ben, 'Ben')));
const opShaft = await anna.evaluate(opShaftOf);
await ben.keyboard.press('Escape');
await opZoomOut(ben, opNearShaft);
await anna.evaluate((grids) => {
  for (const [grid] of grids) window.spare.edit('grid.delete', { grid });
}, opGrids);
for (const page of [anna, ben]) await page.waitForFunction((grids) => grids.every(([grid]) => !document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), opGrids);
const opShaftRecord = await anna.evaluate((id) => window.spare.elements.get(id).el, opShaft);
check(
  opShaftRecord.recipe.op === 'shaft' &&
    opShaftRecord.props['@category'] === '1600' &&
    opShaftRecord.props['@level'] === '1' &&
    opShaftRecord.props['@top.level'] === '2' &&
    opShaftRecord.props['@level.offset'] === `length:q0:${-500 * 6400}` &&
    opShaftRecord.references.length === 0,
  "the shaft Ben draws is in Anna's browser: tied to Level 1, 500 below it, and to Level 2, hosted on nothing",
);
await opFloorHoles(anna, 2);
await opFloorHoles(ben, 2);
pass("and both browsers draw the floor with the shaft's hole as well as the opening's");
await anna.waitForFunction(opAreaIs, '7.86 m²');
await until(opAreaShown, (shown) => shown === '7.86 m²', 'the server works out the floor after the shaft');
pass("the floor's area has dropped by exactly the shaft's 0.64 m², to 7.86 m², on the server and in Anna's palette");
await shot(anna, 'anna-shaft');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.cut_by?.shafts?.length === 1, opFloor);
pass("Ben's page builds the floor with the shaft the server says passes through it");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), opFloor);

// Anna picks the shaft and deletes it, and her undo puts it back.
const opPick = async (page, id, field) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-opening-properties="${id}"] ${field}`);
};
await opPick(anna, opShaft, 'select[data-key="shaft-level"]');
check(
  (await anna.locator('#pv-side input[data-key="shaft-w"]').inputValue()) === '800 mm' &&
    (await anna.locator('#pv-side input[data-key="shaft-top-offset"]').inputValue()) === '0 mm',
  "Anna's palette shows the shaft's size and where it starts and ends",
);
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), opShaft);
await opFloorHoles(ben, 1);
await until(opAreaShown, (shown) => shown === '8.50 m²', 'the floor is whole again without the shaft');
pass("Anna deletes the shaft, and Ben's browser draws the floor without its hole");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'shaft.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body.shaft`), opShaft);
await opFloorHoles(ben, 2);
await opFloorHoles(anna, 2);
await until(opAreaShown, (shown) => shown === '7.86 m²', 'her undo cuts the floor again');
pass("and her undo puts the shaft back, the floor cut again, in both browsers");
// The undo wrote the shaft, so it is Anna's for 30 s: Ben leaves it.
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', opShaft);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A position beside the wall's end is refused in words, under the field, and nothing changes.
await opPick(anna, opId, 'input[data-key="opening-along"]');
const opAlong = '#pv-side input[data-key="opening-along"]';
await anna.locator(opAlong).fill('4000 mm');
await anna.locator(opAlong).press('Enter');
await anna.waitForSelector(`#pv-side [data-problem="opening:${opId}"]`).catch(async () => {
  const seen = await anna.evaluate(
    ([o, w]) => ({
      along: window.spare.elements.get(o)?.el.props['@host.along'],
      wall: window.spare.elements.get(w)?.el.recipe.args,
      toast: document.getElementById('toast-m')?.textContent ?? '',
    }),
    [opId, opWall],
  );
  check(false, `4000 mm along is refused under the field: no refusal came (${JSON.stringify(seen)})`);
});
const opWords = await anna.locator(`#pv-side [data-problem="opening:${opId}"]`).textContent();
check(opWords === `opening ${opId}: it lies outside its wall: an opening is cut inside the wall that hosts it`, `the refusal reads: ${opWords}`);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.props['@host.along'], opId)) === opRecord.props['@host.along'],
  'and the opening is where it was',
);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), opId);

// Ben widens it from his palette once Anna has let go; Anna's browser draws the new width.
await opPick(ben, opId, 'input[data-key="opening-width"]');
const opWide = ben.locator('#pv-side input[data-key="opening-width"]');
check((await opWide.inputValue()) === '1200 mm', "Ben's palette shows the opening's width");
await opWide.fill('1500 mm');
await opWide.press('Enter');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.width === `length:q0:${1500 * 6400}`, opId);
pass("Ben changes its width to 1500 mm, and Anna's browser holds the new record");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), opId);

// A fresh load agrees: the same records, the floor cut as before, nothing built differently.
const opFresh = await signIn('anna');
await opFresh.waitForFunction(opDrawn, opId);
await opFresh.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body.shaft`), opShaft);
await opFresh.waitForFunction(opFloorDrawn, [opFloor, 2]);
for (const id of [opId, opShaft]) {
  const here = await anna.evaluate((one) => window.spare.elements.get(one).hash, id);
  check(
    (await opFresh.evaluate((one) => window.spare.elements.get(one).hash, id)) === here,
    `a fresh load holds the record of ${id} as Anna's page does`,
  );
}
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben], ['the fresh load', opFresh]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the opening's and the shaft's included, matches the server's`);
}

