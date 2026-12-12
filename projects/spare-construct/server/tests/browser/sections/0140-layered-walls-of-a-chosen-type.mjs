console.log('\n   Layered walls, of a chosen type');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of a type she chooses in the wall tool's options, below the seed's floor where
// nothing else is; Ben sees it built of its type's layers, each in its material's colour. Her undo
// and redo of the draw take it away and back. Then Ben places a door on it, which cuts it on the
// kernel's edition, and changes its type's layers: both browsers build it again. Anna touches
// nothing of Ben's after that, and Ben nothing of hers before.
const onPlan = (page, x, y) =>
  page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const at = svg.createSVGPoint();
    at.x = mx;
    at.y = my;
    const screen = at.matrixTransform(svg.getScreenCTM());
    return { x: screen.x, y: screen.y };
  }, [x, y]);
const layeredTypes = await asAnna('wall-types');
check(
  ['wall-brick-veneer-90', 'wall-concrete-200', 'wall-partition-stud-90'].every((id) => layeredTypes.types.some((t) => t.id === id)),
  "the seed's model has the default wall types, made through the log",
);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
const wallTypeField = '#pv-side select[data-key="wall-type"]';
const wallTopField = '#pv-side select[data-key="wall-top"]';
await anna.waitForSelector(wallTypeField);
// An option of a closed select is never visible: it is waited for once it is in the page.
await anna.waitForSelector(`${wallTopField} option[value="2"]`, { state: 'attached' });
check(
  (await anna.locator(`${wallTypeField} option`).count()) === layeredTypes.types.length,
  "the wall tool offers the model's wall types, as the server lists them",
);
check((await anna.locator(wallTopField).inputValue()) === '2', 'and its top is the level above the plan, Level 2');
await anna.locator(wallTypeField).selectOption({ label: 'Concrete 200' });
await anna.waitForSelector('#pv-side [data-layers="wall-concrete-200"]');
check(
  (await anna.locator('#pv-side [data-layers="wall-concrete-200"] tr').count()) === 1,
  "Anna chooses Concrete 200, and the palette lists its one layer",
);
const layeredStart = await onPlan(anna, 2000, 9500);
const layeredEnd = await onPlan(anna, 5000, 9500);
await anna.mouse.click(layeredStart.x, layeredStart.y);
await anna.mouse.click(layeredEnd.x, layeredEnd.y);
const concreteWall = () =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && p.el.props['@type'] === 'wall-concrete-200')
    ?.el.id;
await ben.waitForFunction(concreteWall);
const layeredId = await ben.evaluate(concreteWall);
// How many parts a wall is drawn in: handed to the page as it is, so it takes its values as arguments.
const layeredParts = ([id, count]) =>
  document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length === count;
await ben.waitForFunction(layeredParts, [layeredId, 1]);
pass("Anna's wall appears in Ben's browser, built of its type's one layer");
const layeredRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, layeredId);
check(
  layeredRecord.recipe.args.layers.wall === 'type' &&
    layeredRecord.props['@level'] === '1' &&
    layeredRecord.props['@top.level'] === '2',
  'its record reads its layers from its type, its base tied to Level 1 and its top to Level 2',
);
const concreteMaterial = layeredTypes.materials.find((m) => m.id === 'concrete-regular');
check(
  (await ben.locator(`g.element[data-id="${layeredId}"] polygon.part`).getAttribute('style')) === `fill:${concreteMaterial.cut}`,
  "in its material's colour where the plan cuts it, as the server lists the material",
);
await shot(ben, 'ben-layered-wall');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), layeredId);
pass("Anna's undo takes the wall she drew away, in Ben's browser too");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(layeredParts, [layeredId, 1]);
await anna.waitForFunction(layeredParts, [layeredId, 1]);
pass('and her redo puts it back, built again of its type, in both browsers');

// Ben places a door on it from his own plan.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
const layeredBox = await box(ben, layeredId);
await ben.mouse.click(layeredBox.x + layeredBox.width / 2, layeredBox.y + layeredBox.height / 2);
const doorOnIt = (id) =>
  [...window.spare.elements.values()].find((p) => p.el.references?.[0]?.element === id)?.el.id;
await ben.waitForFunction(doorOnIt, layeredId);
const hostedDoor = await ben.evaluate(doorOnIt, layeredId);
await ben.keyboard.press('Escape');
await anna.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body`), hostedDoor);
pass('a door Ben places on the layered wall is hosted on it, in both browsers');
if (process.env.STACK_GEOMETRY === 'kernel') {
  const cutBy = (names) => names.some((n) => n.role === `tool(${hostedDoor}).head`);
  await until(
    async () => (await asAnna(`shape/${layeredId}`)).built.result.shape?.names ?? [],
    cutBy,
    'the server cuts the wall for the door',
  );
  await anna.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [layeredId, hostedDoor],
  );
  pass("the door cuts the wall's layers, on the server and as Anna's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the door's cut)");
}

// No page edits a wall type's layers yet, so Ben's page sends the edit a layers editor will: a
// 12.5 mm lining either side of the concrete.
const layeredHash = await anna.evaluate((id) => window.spare.elements.get(id).hash, layeredId);
const lining = { function: 'finish', thickness: '12.5 mm', material: 'plasterboard-gypsum', wraps: true };
const concreteLayers = layeredTypes.types.find((t) => t.id === 'wall-concrete-200').assembly.layers;
const linedConcrete = { core: { exterior: 1, interior: 2 }, layers: [lining, ...concreteLayers, lining] };
await ben.evaluate((assembly) => window.spare.edit('wall.type.layers', { type: 'wall-concrete-200', assembly }), linedConcrete);
await ben.waitForFunction(layeredParts, [layeredId, 3]);
await anna.waitForFunction(layeredParts, [layeredId, 3]);
pass("Ben changes the type's layers, and both browsers build the wall again of its three");
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).hash, layeredId)) === layeredHash,
  'and no wall was written: it reads its type',
);
await until(
  async () => (await asAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200').thickness,
  (thickness) => thickness === '225 mm',
  'the type is 225 mm thick',
);
// An edit claims its piece for 30 s. Ben lets go of the type at once, or the next section's OK on
// Anna's page, within those 30 s in a run from the start, is refused with "Ben is working on this."
// (#1679's first run on GitHub).
await ben.evaluate(() => window.spare.edit('element.release', { element: 'wall-concrete-200' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the layered wall's included, matches the server's`);
}
await shot(anna, 'anna-layered-wall');

