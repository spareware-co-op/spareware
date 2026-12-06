console.log('\n   Roofs, on a rectangle');
// Covers: app/tools/architecture/roof.js crates/construct-roofs/ crates/construct-api/src/cloud/roofs.rs
//   crates/construct-regen/src/roofs.rs crates/construct-regen/src/roof_plan.rs crates/construct-types/
//   crates/construct-materials/ crates/construct-regen/src/catalog.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
// Anna makes a gable roof over the seed building, of a type she chooses in the roof tool's options;
// Ben sees it, its ridge drawn from its record. A roof the server refuses (hips) is turned back in the
// server's words beside the tool, and nothing is drawn wrongly. She picks the roof, reads its area,
// and lets go of it; only then does Ben pick it and change its pitch, and Anna sees the new pitch
// and slope area. Ben lets go; Anna deletes the roof and undoes the delete, and a fresh load of
// Ben's page agrees.
const roofHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await roofHome(anna);
await roofHome(ben);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:roof"]');
const roofTypeField = '#pv-side select[data-key="roof-type"]';
await anna.waitForSelector(`${roofTypeField} option[value="roof-steel-rafter-150"]`, { state: 'attached' });
check(
  (await asAnna('roof-types')).types.length === 2 && (await anna.locator(`${roofTypeField} option`).count()) === 2,
  'the roof tool has the server make its default roof types through the log, and offers them',
);
await anna.locator(roofTypeField).selectOption({ label: 'Sheet steel on 150 rafters' });
await anna.waitForSelector('#pv-side [data-roof-layers="roof-steel-rafter-150"]');
check(
  (await anna.locator('#pv-side [data-roof-layers="roof-steel-rafter-150"] tr').count()) === 3 &&
    (await anna.locator('#pv-side select[data-key="roof-form"]').inputValue()) === 'gable',
  'Anna chooses the steel roof type, and the palette lists its three layers, outside first, and a gable',
);
const roofClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
const roofFootprint = [[0, 0], [12000, 0], [12000, 8000], [0, 8000]];
await roofClicks(anna, [...roofFootprint, roofFootprint[0]]);
await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
await anna.keyboard.press('Enter');
const roofOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'roof')?.el.id;
await ben.waitForFunction(roofOf);
const roofId = await ben.evaluate(roofOf);
const roofDrawn = (id) =>
  document.querySelector(`g.element[data-id="${id}"] path.roof[data-form="gable"]`) &&
  document.querySelector(`g.element[data-id="${id}"] [data-roof-ridge]`);
await ben.waitForFunction(roofDrawn, roofId);
pass("Anna's gable roof appears in Ben's browser, its ridge drawn from its record");
const roofRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, roofId);
check(
  roofRecord.recipe.op === 'roof' &&
    roofRecord.recipe.args.layers.type === 'layers' &&
    roofRecord.props['@type'] === 'roof-steel-rafter-150' &&
    roofRecord.props['@level'] === '1' &&
    roofRecord.recipe.args.edges.filter((edge) => edge.pitch).length === 2,
  'its record reads its layers from the type she chose, its base tied to Level 1, two edges rising',
);
await shot(ben, 'ben-roof');

const roofRead = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
// A hip roof: Anna chooses the form Hip, leaves the edges it rises from blank (every edge), and
// sketches a second footprint clear of the gable. Both browsers draw its ridge and its four hips from
// the lines the server gave; the server's quantities read it; her undo takes it away from both and her
// redo brings it back; a pitch of its own on one edge, which would meet its neighbours at a hip at two
// pitches, is turned back by name; and a last undo leaves the plan as the gable alone.
await anna.locator('#pv-side select[data-key="roof-form"]').selectOption('hip');
await anna.waitForFunction(() => document.querySelector('#pv-side input[data-key="roof-eaves"]') !== null);
await roofClicks(anna, [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500], [7000, -2300]]);
await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
await anna.keyboard.press('Enter');
const roofsOf = () => [...window.spare.elements.values()].filter((p) => p.el.kind === 'roof').map((p) => p.el.id);
await ben.waitForFunction((n) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'roof').length === n, 2);
const hipId = (await ben.evaluate(roofsOf)).find((id) => id !== roofId);
const hipDrawn = (id) => {
  const group = document.querySelector(`g.element[data-id="${id}"]`);
  const count = (kind) => group?.querySelectorAll(`[data-roof-line="${kind}"]`).length;
  return group?.querySelector('path.roof[data-form="solved"]') && count('hip') === 4 && count('ridge') === 1;
};
await ben.waitForFunction(hipDrawn, hipId);
await anna.waitForFunction(hipDrawn, hipId);
pass("Anna's hip roof appears in both browsers, its ridge and four hips drawn from the lines the server gave");
const hipBuilt = (id) => (window.spare.elements.get(id)?.shape?.displays?.[0]?.parts?.length ?? 0) >= 1;
await ben.waitForFunction(hipBuilt, hipId);
await anna.waitForFunction(hipBuilt, hipId);
pass('both browsers built the hip roof for the 3D view, each layer a part of its shape');
await shot(ben, 'ben-roof-hip');

const hipShown = await until(
  () => asAnna(`parameters/${hipId}`),
  (view) => ['roof.area', 'roof.slope-area', 'roof.ridge-height'].every((id) => view.parameters?.some((p) => p.id === id && p.from === 'read-only')),
  'the server works out the plan area, the slope area and the ridge height of the hip roof',
);
const hipPlanArea = roofRead(hipShown, 'roof.area');
const hipSlopeArea = roofRead(hipShown, 'roof.slope-area');
const hipRidge = roofRead(hipShown, 'roof.ridge-height');
check(
  /^[0-9.]+ m²$/.test(hipPlanArea) && /^[0-9.]+ m²$/.test(hipSlopeArea) && Number.parseFloat(hipSlopeArea) > Number.parseFloat(hipPlanArea) && !!hipRidge,
  `the server gives the hip roof's plan area ${hipPlanArea}, slope area ${hipSlopeArea} and ridge height ${hipRidge}`,
);
await anna.keyboard.press('Escape');
const hipAt = await onPlan(anna, 8500, -1400);
await anna.mouse.click(hipAt.x, hipAt.y);
await anna.waitForFunction(
  ([area, slope, ridge]) =>
    document.querySelector('#pv-side [data-read-only="roof.area"]')?.textContent === area &&
    document.querySelector('#pv-side [data-read-only="roof.slope-area"]')?.textContent === slope &&
    document.querySelector('#pv-side [data-read-only="roof.ridge-height"]')?.textContent === ridge,
  [hipPlanArea, hipSlopeArea, hipRidge],
);
check(
  (await anna.locator('#pv-side select[data-key="roof-own-form"]').inputValue()) === 'hip' &&
    (await anna.locator('#pv-side input[data-key^="roof-edge-pitch:"]').count()) === 4,
  "Anna's palette reads the roof as a hip roof with a pitch for each of its four edges, and the server's quantities read-only",
);
await shot(anna, 'anna-roof-hip');

// Refused by name: one edge at another pitch would meet its neighbours at a hip at two pitches.
const hipEdge = anna.locator('#pv-side input[data-key="roof-edge-pitch:1"]');
await hipEdge.fill('1:2');
await hipEdge.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="roof-edit"]');
const roofRefusal = await anna.locator('#pv-side [data-problem="roof-edit"]').textContent();
check(
  /slope at different pitches where their planes meet/.test(roofRefusal) &&
    (await anna.evaluate((id) => window.spare.elements.get(id).el.recipe.args.edges.every((e) => e.pitch === 'slope:1/4' || !e.pitch), hipId)),
  "a pitch of its own on one edge of a hip roof is turned back in the server's words, and the roof is as it was",
);
await shot(anna, 'anna-roof-refused');

// Anna's undo takes the hip roof away from both browsers and her redo brings it back, drawn as before.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
pass("Anna's undo takes the hip roof away from both browsers");
await anna.waitForSelector('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(hipDrawn, hipId);
await anna.waitForFunction(hipDrawn, hipId);
pass("Anna's redo brings the hip roof back, drawn as before in both browsers");
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`) !== null, hipId);
const hipAgain = await asAnna(`parameters/${hipId}`);
check(
  roofRead(hipAgain, 'roof.area') === hipPlanArea && roofRead(hipAgain, 'roof.slope-area') === hipSlopeArea,
  'the quantities of the redone hip roof are the same',
);

// A last undo leaves the plan as it was before the hip roof, the gable alone.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForSelector('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
// Each page gets its own wait: Ben's page showing the hip roof gone says nothing yet of Anna's, which
// takes the undo's result when the server's answer reaches her (#1434).
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
check(
  (await ben.evaluate(roofsOf)).length === 1 && (await anna.evaluate(roofsOf)).length === 1,
  'a last undo leaves the gable roof alone in both browsers',
);
await anna.keyboard.press('Escape');

// Its area and what else the server works out of it, in units, apart from what a person sets.
const roofShown = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => view.parameters?.some((p) => p.id === 'roof.area' && p.from === 'read-only'),
  'the server works out the area of the roof',
);
const roofArea = roofRead(roofShown, 'roof.area');
const roofSlopeArea = roofRead(roofShown, 'roof.slope-area');
check(/^[0-9.]+ m²$/.test(roofArea) && roofRead(roofShown, 'roof.pitch') !== undefined, `the server gives its area in the document's units, ${roofArea}`);
const roofAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="roof.area"]')?.textContent === shown;
// Picked in its overhang, where no wall is: the roof alone is there.
const roofAtAnna = await onPlan(anna, -150, 4000);
await anna.mouse.click(roofAtAnna.x, roofAtAnna.y);
await anna.waitForFunction(roofAreaIs, roofArea);
check(
  (await anna.locator('#pv-side input[data-key="roof-own-pitch"]').inputValue()) === '1:4' &&
    (await anna.locator('#pv-side input[data-key="roof-own-overhang"]').inputValue()) === '300 mm',
  "Anna's palette shows its pitch and overhang as typed, and its area read-only",
);
// An uneven gable: edge 1 at 1:3 against edge 3 at 1:4; Ben sees both pitches and the same gable drawn.
const gableEdge = anna.locator('#pv-side input[data-key="roof-edge-pitch:1"]');
await gableEdge.fill('1:3');
await gableEdge.press('Enter');
await ben.waitForFunction(
  (id) => {
    const edges = window.spare.elements.get(id)?.el.recipe.args.edges;
    return edges?.[0].pitch === 'slope:1/3' && edges[2].pitch === 'slope:1/4';
  },
  roofId,
);
const roofUneven = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => roofRead(view, 'roof.slope-area') !== roofSlopeArea,
  "the server works out the uneven gable's slope area",
);
await ben.waitForFunction(roofDrawn, roofId);
check(
  roofRead(roofUneven, 'roof.area') === roofArea,
  "Anna's pitch of its own on one face makes an uneven gable in Ben's browser, with the same area in plan",
);
const roofUnevenArea = roofRead(roofUneven, 'roof.slope-area');
await shot(anna, 'anna-roof-area');
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', roofId);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), roofId);
pass('Anna lets go of the roof, and Ben sees it free');

// Ben changes its pitch; Anna sees the new pitch and the new slope area, and the same area in plan.
const roofAtBen = await onPlan(ben, -150, 4000);
await ben.mouse.click(roofAtBen.x, roofAtBen.y);
await ben.waitForFunction(roofAreaIs, roofArea);
const roofPitch = ben.locator('#pv-side input[data-key="roof-own-pitch"]');
await roofPitch.fill('1:2');
await roofPitch.press('Enter');
await anna.waitForFunction(
  (id) => window.spare.elements.get(id)?.el.recipe.args.edges[0].pitch === 'slope:1/2',
  roofId,
);
const roofSteeper = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => roofRead(view, 'roof.slope-area') !== roofUnevenArea,
  'the server works out the new slope area',
);
check(
  roofRead(roofSteeper, 'roof.area') === roofArea && /^[0-9.]+ m²$/.test(roofRead(roofSteeper, 'roof.slope-area')),
  "Ben's new pitch reaches Anna's browser, with a new slope area and the same area in plan",
);
await shot(ben, 'ben-roof-pitch');

// Ben lets go; Anna deletes the roof, and her undo puts it back.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), roofId);
const roofAtAnnaAgain = await onPlan(anna, -150, 4000);
await anna.mouse.click(roofAtAnnaAgain.x, roofAtAnnaAgain.y);
await anna.waitForFunction(roofAreaIs, roofArea);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), roofId);
pass("Anna deletes the roof, and it is gone from Ben's plan");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(roofDrawn, roofId);
await anna.waitForFunction(roofDrawn, roofId);
pass("Anna's undo puts the roof back, in both browsers");

// A fresh load agrees: the same roof, pitch and ridge, drawn from the server's records.
await ben.reload();
await ben.waitForSelector('html[data-stack="ready"]');
await roofHome(ben);
await ben.waitForFunction(roofDrawn, roofId);
const roofReloaded = await ben.evaluate((id) => window.spare.elements.get(id).el, roofId);
check(
  roofReloaded.recipe.args.edges[0].pitch === 'slope:1/2' && roofReloaded.recipe.args.edges[2].pitch === 'slope:1/2',
  'a fresh load of Ben’s page shows the same roof, at the pitch Ben gave it',
);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the roof's included, matches the server's`);
}

