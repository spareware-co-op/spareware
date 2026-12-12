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
// drags it by its body: as in the other program, it moves square to its line only, and the first
// wall's end goes with it (piece A240). Each time the first wall is put right, in both browsers and
// in a fresh load.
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
const cornerStart = await onPlan(anna, 5000, 9500);
const cornerEnd = await onPlan(anna, 5000, 10300);
await anna.mouse.click(cornerStart.x, cornerStart.y);
await anna.mouse.click(cornerEnd.x, cornerEnd.y);
await anna.keyboard.press('Escape');
const secondWall = (first) =>
  [...window.spare.elements.values()].find((p) => p.el.props['@type'] === 'wall-concrete-200' && p.el.id !== first)?.el.id;
await ben.waitForFunction(secondWall, layeredId);
const cornerId = await ben.evaluate(secondWall, layeredId);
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

// Dragged by its body, pulled east and a little north: only the part square to its line counts, so
// it moves east alone and keeps its length, and the first wall's end, joined to it, goes with it, so
// the two still meet. While she drags, the page draws where it will go and sends nothing; let go, it
// is one `wall.drag` edit. The corner wall's ends before it are kept for the undo below.
const endsOf = (page, ids) =>
  page.evaluate(
    (list) => JSON.stringify(list.map((w) => [window.spare.elements.get(w)?.el.recipe.args.start, window.spare.elements.get(w)?.el.recipe.args.end])),
    ids,
  );
const cornerBeforeDrag = await endsOf(anna, [cornerId]);
const wallsBeforeDrag = await endsOf(anna, [cornerId, layeredId]);
{
  const from = await box(anna, cornerId);
  await anna.evaluate(([x, y]) => { window.__dragX = x; window.__dragY = y; }, [from.x + from.width / 2, from.y + from.height / 2]);
}
await drag(anna, cornerId, 150, 40);
// A straight line has no area, so it is waited for as there, not as seen.
await anna.waitForSelector(`#pv-canvas [data-grips="${cornerId}"] .dd`, { state: 'attached' });
const endsWhileDragged = await endsOf(anna, [cornerId, layeredId]);
const stepWhileDragged = await anna.evaluate(() => window.spare.steps.undo?.cmd);
if (endsWhileDragged !== wallsBeforeDrag || stepWhileDragged === 'wall.drag') {
  const under = await anna.evaluate(() => { const at = document.elementsFromPoint(window.__dragX ?? 0, window.__dragY ?? 0); return at.slice(0, 4).map((e) => `${e.tagName}.${e.getAttribute('class')}`).join(' > '); });
  console.log(`      ends before ${wallsBeforeDrag}, while dragged ${endsWhileDragged}; last step ${stepWhileDragged}; tool ${await anna.evaluate(() => window.spare.tool ?? '')}`);
  console.log(`      under the pointer at the start: ${under}`);
}
check(
  endsWhileDragged === wallsBeforeDrag && stepWhileDragged !== 'wall.drag',
  'while she drags the corner wall, her page draws where it will go and sends nothing',
);
await anna.mouse.up();
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.drag');
const mmOf = (stored) => Number(String(stored).split(':').pop()) / 6400;
for (const page of [anna, ben]) {
  await page.waitForFunction(([ids, was]) => JSON.stringify(ids.map((w) => [window.spare.elements.get(w)?.el.recipe.args.start, window.spare.elements.get(w)?.el.recipe.args.end])) !== was, [
    [cornerId, layeredId],
    wallsBeforeDrag,
  ]);
}
const [[cornerWas], [cornerNow, firstNow]] = [JSON.parse(cornerBeforeDrag), JSON.parse(await endsOf(ben, [cornerId, layeredId]))];
const cornerXs = cornerNow.map((point) => mmOf(point[0]));
check(
  cornerXs[0] === cornerXs[1] &&
    cornerXs[0] > mmOf(cornerWas[0][0]) &&
    cornerNow.every((point, end) => mmOf(point[1]) === mmOf(cornerWas[end][1])),
  `the corner wall moved east only, square to its line, and kept its length (now at x ${cornerXs[0]} mm)`,
);
check(
  firstNow.some((point) => JSON.stringify(point) === JSON.stringify(cornerNow[0])),
  "and the first wall's end went with it: both pages hold the two walls meeting at the new corner",
);
await until(
  async () => await filledByServer(layeredId),
  (text) => text !== cornered,
  "the server works the first wall's end at the new corner",
);
const draggedCorner = await filledByServer(layeredId);
await bothTake(layeredId, draggedCorner, "both pages take the server's filling of the first wall at the new corner");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the joined walls included, matches the server's`);
}
const freshWalls = await signIn('ben');
await freshWalls.waitForFunction((id) => window.spare.elements.get(id)?.fill, layeredId);
check(
  (await filledOnPage(freshWalls, layeredId)) === draggedCorner &&
    JSON.stringify(await spots(freshWalls, layeredId)) === JSON.stringify(await spots(anna, layeredId)),
  'a freshWalls load takes the first wall as the server has it now, and draws it as the others do',
);
await freshWalls.context().close();

