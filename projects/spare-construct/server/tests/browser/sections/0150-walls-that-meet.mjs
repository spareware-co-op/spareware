console.log('\n   Walls that meet');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
//   app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a second Concrete 200 wall from the end of the first, to make a corner: the server
// re-works the first wall's end, and both browsers take what it says (`filled`) for that wall, as
// they take it for the wall that was drawn. Then she deletes the new wall and undoes that, and
// moves it away: each time the first wall is put right, in both browsers and in a fresh load.
// Everything here is Anna's own wall, so Ben takes nothing of hers and she nothing of his.
const filledByServer = async (id) => JSON.stringify((await asAnna(`filled/${id}`)).recipe);
const filledOnPage = (page, id) => page.evaluate((w) => JSON.stringify(window.spare.elements.get(w)?.fill?.recipe), id);
const bothTake = async (id, want, label) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(([w, text]) => JSON.stringify(window.spare.elements.get(w)?.fill?.recipe) === text, [id, want]);
  }
  pass(label);
};
const freeEnd = await filledByServer(layeredId);
check((await filledOnPage(ben, layeredId)) === freeEnd, "the first wall's end is free, and both pages hold the server's filling of it");
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector(wallTypeField);
await anna.locator(wallTypeField).selectOption({ label: 'Concrete 200' });
// The corner wall starts on the first wall's end, snapped onto it as the pointer comes to it (the
// first wall's free first click put it a part of a millimetre off a round number): the two ends are
// one point, exactly, as a later drag of that end needs.
const cornerStart = await onPlan(anna, 5000, 9500);
const cornerEnd = await onPlan(anna, 5000, 10300);
await anna.mouse.move(cornerStart.x + 4, cornerStart.y + 4);
await anna.mouse.move(cornerStart.x, cornerStart.y, { steps: 3 });
await anna.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
const cornerMark = await anna.evaluate(() => {
  const mark = document.querySelector('#pv-canvas g.snap-mark');
  return mark ? `${mark.dataset.snap} at ${mark.dataset.at}` : 'no snap mark';
});
await anna.mouse.click(cornerStart.x, cornerStart.y);
await anna.mouse.click(cornerEnd.x, cornerEnd.y);
await anna.keyboard.press('Escape');
const secondWall = (first) =>
  [...window.spare.elements.values()].find((p) => p.el.props['@type'] === 'wall-concrete-200' && p.el.id !== first)?.el.id;
await ben.waitForFunction(secondWall, layeredId);
const cornerId = await ben.evaluate(secondWall, layeredId);
const [firstEnd, cornerFirst] = await ben.evaluate(
  ([a, b]) => [JSON.stringify(window.spare.elements.get(a).el.recipe.args.end), JSON.stringify(window.spare.elements.get(b).el.recipe.args.start)],
  [layeredId, cornerId],
);
check(firstEnd === cornerFirst, `the corner wall starts exactly on the first wall's end, ${firstEnd} (${cornerMark}; it starts at ${cornerFirst})`);
await until(
  async () => await filledByServer(layeredId),
  (text) => text !== freeEnd,
  "the server works the first wall's end for the wall that meets it",
);
const cornered = await filledByServer(layeredId);
await bothTake(layeredId, cornered, "a wall drawn to meet it: both pages take the server's filling of the first wall's end");
const spots = (page, id) => page.evaluate((w) => [...document.querySelectorAll(`g.element[data-id="${w}"] polygon.part`)].map((p) => p.getAttribute('points')), id);
check(
  JSON.stringify(await spots(anna, layeredId)) === JSON.stringify(await spots(ben, layeredId)),
  "and draw the first wall's layers alike",
);

// Deleted: the first wall's end is free again.
const cornerBox = await box(anna, cornerId);
await anna.mouse.click(cornerBox.x + cornerBox.width / 2, cornerBox.y + cornerBox.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), cornerId);
await bothTake(layeredId, freeEnd, 'the corner wall deleted: both pages put the first wall right, its end free again');

// Her undo puts the corner wall back, and the first wall's end is worked again.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body`), cornerId);
await bothTake(layeredId, cornered, 'her undo brings the corner wall back, and both pages take the first wall as it was at the corner');

// Moved away: the walls no longer meet. The drag sends a move every few milliseconds; where the
// corner wall stands before it is kept for the undo below, which takes the whole drag back.
const cornerBeforeDrag = await position(anna, cornerId);
await drag(anna, cornerId, 150, 0);
await anna.mouse.up();
await bothTake(layeredId, freeEnd, 'the corner wall moved away: both pages put the first wall right again');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the joined walls included, matches the server's`);
}
const freshWalls = await signIn('ben');
await freshWalls.waitForFunction((id) => window.spare.elements.get(id)?.fill, layeredId);
check(
  (await filledOnPage(freshWalls, layeredId)) === freeEnd &&
    JSON.stringify(await spots(freshWalls, layeredId)) === JSON.stringify(await spots(anna, layeredId)),
  'a freshWalls load takes the first wall as the server has it now, and draws it as the others do',
);
await freshWalls.context().close();

