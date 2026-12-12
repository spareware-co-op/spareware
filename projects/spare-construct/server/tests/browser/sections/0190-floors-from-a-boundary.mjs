console.log('\n   Floors, from a boundary');
// Covers: app/tools/architecture/floor.js app/tools/architecture/sketch-mode.js /design/ribbon/ribbon.js
//   crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs crates/construct-shapes/src/sketch.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// The floor tool is sketch mode, as the other program's (construct-standard 04, B, C and F): its tab
// "Create Floor Boundary", Pick Walls chosen. Anna chooses Line there and sketches an L-shaped floor
// with a hole, of a type she chooses in the palette, south of the building where nothing else is,
// each loop closed on its first corner, which ends the chain; Finish Edit Mode makes it and leaves
// the tool. Ben sees it, its hole drawn from its record. Lines that cross are refused before
// anything is sent, in the other program's box and words, the two lines highlighted; Continue goes
// back to the sketch, and Cancel Edit Mode asks first ("Sketch Discarded"): No stays, Yes leaves. Her
// undo and redo of the draw take it away and put it back. Then she picks it, reads its area in
// units, and lets go of it; only then does Ben pick it, read the same, and delete it, so the plan
// ends as it began.
const floorHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await floorHome(anna);
await floorHome(ben);
check((await asAnna('floor-types')).types.length === 0, 'the seed has no floor types yet');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
const floorTypeField = '#pv-side select[data-key="floor-type"]';
await anna.waitForSelector(`${floorTypeField} option[value="floor-concrete-150-screed-50"]`, { state: 'attached' });
const floorTypesMade = await asAnna('floor-types');
check(
  floorTypesMade.types.length === 3 && (await anna.locator(`${floorTypeField} option`).count()) === 3,
  'the floor tool has the server make its default floor types through the log, and offers them',
);
await anna.locator(floorTypeField).selectOption({ label: 'Concrete 150, 50 screed' });
await anna.waitForSelector('#pv-side [data-floor-layers="floor-concrete-150-screed-50"]');
check(
  (await anna.locator('#pv-side [data-floor-layers="floor-concrete-150-screed-50"] tr').count()) === 2,
  'Anna chooses Concrete 150, 50 screed, and the palette lists its two layers, top first',
);
// Corners in the model's millimetres, clicked where the plan draws them.
const floorClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
// Sketch mode: Line chosen on the tool's tab, each loop clicked corner by corner and closed on its
// first corner (which ends the chain), and Finish Edit Mode.
const hintIs = (page, words) => page.waitForFunction((w) => document.querySelector('#hint')?.textContent === w, words);
// The plan is drawn on the next frame: a count is read once it settles on `n` (true), or after 5 s (false).
const sketchLinesAre = (page, n) =>
  page.waitForFunction((n) => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === n, n, { timeout: 5000 }).then(
    () => true,
    () => false,
  );
const sketchLoops = async (page, loops) => {
  await page.click('#ribbon [data-act="stacksketchdraw"][data-a="line"]');
  await hintIs(page, 'Click to enter line start point.');
  for (const loop of loops) await floorClicks(page, [...loop, loop[0]]);
};
const finishSketch = async (page) => {
  await page.click('#ribbon [data-act="stacksketchfinish"]');
  await page.waitForFunction(() => S.tool === 'select');
};
await anna.locator('#ribbon [role="tab"]', { hasText: 'Create Floor Boundary' }).waitFor();
await hintIs(anna, 'Pick walls to create lines.');
check(
  (await anna.locator('#ribbon [data-act="stacksketchdraw"][data-a="pick-walls"][aria-pressed="true"]').count()) === 1 &&
    (await anna.locator('#ribbon [data-act="stacksketchfinish"]').count()) === 1 &&
    (await anna.locator('#ribbon [data-act="stacksketchcancel"]').count()) === 1,
  'the floor tool opens sketch mode: its tab Create Floor Boundary, Pick Walls chosen, Finish and Cancel Edit Mode',
);
const floorEdge = [[7000, -2300], [10000, -2300], [10000, -1300], [8500, -1300], [8500, -500], [7000, -500]];
const floorHole = [[7500, -2000], [8000, -2000], [8000, -1600], [7500, -1600]];
await sketchLoops(anna, [floorEdge]);
await hintIs(anna, 'Click to enter line start point.');
check((await sketchLinesAre(anna, 6)), 'her edge, six lines, closes on its first corner and the chain ends');
await sketchLoops(anna, [floorHole]);
check((await sketchLinesAre(anna, 10)), 'and a hole inside it, four more');
await finishSketch(anna);
const floorOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'floor')?.el.id;
await ben.waitForFunction(floorOf);
const floorId = await ben.evaluate(floorOf);
const floorDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] path.floor[data-holes="1"]`);
await ben.waitForFunction(floorDrawn, floorId);
pass("Anna's floor appears in Ben's browser, its hole drawn from its record");
const floorRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, floorId);
check(
  floorRecord.recipe.op === 'floor' &&
    floorRecord.recipe.args.layers.type === 'layers' &&
    floorRecord.props['@type'] === 'floor-concrete-150-screed-50' &&
    floorRecord.props['@level'] === '1',
  'its record reads its layers from the type she chose, its top tied to Level 1',
);
await shot(ben, 'ben-floor');

// Lines that cross: refused before anything is sent, in the other program's box and words.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await sketchLoops(anna, [[[11000, -2300], [12500, -800], [12500, -2300], [11000, -800]]]);
await anna.click('#ribbon [data-act="stacksketchfinish"]');
await anna.waitForSelector('#sketch-box [data-sketch-box="error"]');
check(
  (await anna.locator('#sketch-box [data-sketch-words]').textContent()) ===
    'Lines cannot intersect each other. The highlighted lines currently intersect.' &&
    (await anna.locator('#sketch-box .sketch-box-h').textContent()) === 'Error - cannot be ignored' &&
    (await anna.locator('#pv-canvas .sketch-fault').count()) === 2 &&
    (await anna.evaluate(() => window.spare.pending.length === 0 && [...window.spare.elements.values()].filter((p) => p.el.kind === 'floor').length === 1)),
  "lines that cross stop Finish in the other program's box and words, the two that cross highlighted, nothing sent",
);
await shot(anna, 'anna-floor-refused');
await anna.click('#sketch-box [data-act="stacksketchcontinue"]');
await anna.waitForSelector('#sketch-box', { state: 'detached' });
check((await sketchLinesAre(anna, 4)) && (await anna.locator('#pv-canvas .sketch-fault').count()) === 0, 'Continue goes back to the sketch as it was');
await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.waitForSelector('#sketch-box [data-sketch-box="ask"]');
check(
  /Quitting cannot be undone\. Are you sure you want to discard Floor\?/.test(await anna.locator('#sketch-box').textContent()),
  'Cancel Edit Mode with lines drawn asks first, in the other program\'s words',
);
await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="no"]');
await anna.waitForSelector('#sketch-box', { state: 'detached' });
check((await anna.evaluate(() => S.tool)) === 'floor' && (await sketchLinesAre(anna, 4)), 'No keeps the sketch');
await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="yes"]');
await anna.waitForFunction(() => S.tool === 'select' && !document.querySelector('#pv-canvas [data-sketch-line]'));
pass('Yes leaves sketch mode with nothing made');

await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), floorId);
pass("Anna's undo takes the floor she drew away, in Ben's browser too");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(floorDrawn, floorId);
await anna.waitForFunction(floorDrawn, floorId);
pass('and her redo puts it back, in both browsers');

// Its area and what else the server works out of it, in units, apart from what a person sets.
const floorInside = async (page) => onPlan(page, 9500, -1800);
const floorShown = await until(
  () => asAnna(`parameters/${floorId}`),
  (view) => view.parameters?.some((p) => p.id === 'floor.area' && p.from === 'read-only'),
  'the server works out the area of the floor',
);
const floorArea = floorShown.parameters.find((p) => p.id === 'floor.area').shown;
check(/^[0-9.]+ m²$/.test(floorArea), `the server gives its area in the document's units, ${floorArea}`);
const floorAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="floor.area"]')?.textContent === shown;
const floorAtAnna = await floorInside(anna);
await anna.mouse.click(floorAtAnna.x, floorAtAnna.y);
await anna.waitForFunction(floorAreaIs, floorArea);
check(
  (await anna.locator('#pv-side [data-read-only-rows] input').count()) === 0 &&
    (await anna.locator('#pv-side input[aria-label="Height Offset From Level"]').inputValue()) === '0 mm',
  "Anna's palette shows it read-only, apart from the floor's type, level and offset",
);
await shot(anna, 'anna-floor-area');
// Picking it claimed it for her, as her redo had: Ben waits until she lets go.
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', floorId);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), floorId);
pass('Anna lets go of the floor, and Ben sees it free');
const floorAtBen = await floorInside(ben);
await ben.mouse.click(floorAtBen.x, floorAtBen.y);
await ben.waitForFunction(floorAreaIs, floorArea);
pass('Ben picks it and reads the same area in his palette');
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), floorId);
pass("Ben deletes it, and it is gone from Anna's plan");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the floor's included, matches the server's`);
}

