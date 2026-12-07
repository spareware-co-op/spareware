console.log('\n   Wall handles');
// Covers: app/tools/modify/wall-grips.js crates/construct-modify/src/ends.rs
//   crates/construct-modify/src/flip.rs crates/construct-api/src/cloud/walls/handles.rs
//   crates/construct-api/src/cloud/modify.rs app/core/selection.js
// Anna picks the first wall: a dot at each end and a pair of flip arrows off its exterior face. She
// drags its end at the corner a metre on, by its dot: the corner wall's start goes with it, and
// Ben's door on it is not written, in both browsers; her undo takes the drag back. A drag of its
// start past the door is refused in the server's words, beside the wall's properties, and writes
// nothing. She clicks the flip arrows, then presses Space: the wall flips and flips back, in Ben's
// browser too, and two undos leave it as it was. Then she lets go of it. Ben touches none of it.
const recordOn = (page, id) => page.evaluate((w) => JSON.stringify(window.spare.elements.get(w)?.el ?? null), id);
const gripsOf = (id) => `#pv-canvas g.wall-grips[data-grips="${id}"]`;
const storedAt = (x, y) => JSON.stringify([`length:q0:${x * 6400}`, `length:q0:${y * 6400}`]);
const holds = (page, [id, arg, want]) =>
  page.waitForFunction(([w, a, text]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args[a]) === text, [id, arg, want]);
const asBefore = (page, id, want) =>
  page.waitForFunction(([w, text]) => JSON.stringify(window.spare.elements.get(w)?.el ?? null) === text, [id, want]);
const dragEnd = async (page, id, end, [x, y]) => {
  const dot = await boxOf(page.locator(`${gripsOf(id)} [data-wall-end="${end}"]`), `${id}'s end dot`);
  const [hx, hy] = [dot.x + dot.width / 2, dot.y + dot.height / 2];
  const to = await onPlan(page, x, y);
  await page.mouse.move(hx, hy);
  await page.mouse.down();
  for (let i = 1; i <= 10; i += 1) {
    await page.mouse.move(hx + ((to.x - hx) * i) / 10, hy + ((to.y - hy) * i) / 10);
    await page.waitForTimeout(16);
  }
  // Where the snaps put the end as it is let go: the snap the page marks there, null with none.
  await page.waitForTimeout(50);
  const mark = await page.evaluate(() => document.querySelector('#pv-canvas g.snap-mark')?.dataset.at ?? null);
  await page.mouse.up();
  return mark;
};
// A point a snap marked, as the server stores it, or the point aimed at when none was marked.
const landedAt = (mark, [x, y]) => {
  if (mark === null) return storedAt(x, y);
  const [mx, my] = mark.split(' ').map(Number);
  return JSON.stringify([`length:q0:${Math.round(mx * 6400)}`, `length:q0:${Math.round(my * 6400)}`]);
};
const undoOnce = async (page, cmd) => {
  await page.waitForFunction((c) => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === c, cmd);
  await page.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
};
const firstBefore = await recordOn(anna, layeredId);
const cornerBefore = await recordOn(anna, cornerId);
const doorBefore = await recordOn(anna, hostedDoor);
await anna.keyboard.press('Escape');
await pickWall(anna, layeredId);
await anna.waitForSelector(`${gripsOf(layeredId)} [data-wall-end="1"]`);
check(
  (await anna.locator(`${gripsOf(layeredId)} [data-wall-end]`).count()) === 2 &&
    (await anna.locator(`${gripsOf(layeredId)} [data-wall-flip] polygon`).count()) === 2,
  'Anna picks the first wall: a dot at each end, and a pair of flip arrows',
);

// Dragged a metre on from where it was, the end moves by whole increments, unless a snap in reach
// takes it: then it is exactly on the snap her page marked.
const whMark = await dragEnd(anna, layeredId, 1, [6000, 9500]);
const whEnd = landedAt(whMark, [6000, 9500]);
for (const page of [anna, ben]) {
  await holds(page, [layeredId, 'end', whEnd]).catch(async () =>
    check(false, `the dragged end is stored at ${whEnd} (snap marked: ${whMark ?? 'none'}); it is at ${JSON.stringify((await page.evaluate((w) => window.spare.elements.get(w)?.el.recipe.args.end, layeredId)))}`),
  );
  await holds(page, [cornerId, 'start', whEnd]).catch(async () => {
    const [mine, corner] = await page.evaluate(
      (ids) => ids.map((w) => JSON.stringify({ args: window.spare.elements.get(w)?.el.recipe.args, at: window.spare.elements.get(w)?.el.placement })),
      [layeredId, cornerId],
    );
    check(false, `the corner wall's start goes with the end to ${whEnd} (snap marked: ${whMark ?? 'none'}); the wall is ${mine}, the corner wall ${corner}`);
  });
}
pass(`Anna drags the wall's end at the corner a metre on (${whMark === null ? 'by whole increments' : `onto the snap marked at ${whMark}`}), and in both browsers the corner wall's start goes with it`);
check((await recordOn(ben, hostedDoor)) === doorBefore, "and Ben's door on it is not written: it keeps its place along the wall from its start");
// The drag was the handle's, not a selection box: the wall alone is still chosen, its handles shown.
await anna.waitForSelector(`${gripsOf(layeredId)} [data-wall-end="0"]`);
check(
  (await anna.locator('#pv-canvas .sel-many').count()) === 0 && (await anna.locator('#pv-canvas .sel-box').count()) === 0,
  'the drag chose nothing else: the wall alone stays chosen, with its handles',
);
await shot(anna, 'anna-wall-end-dragged');
// Ben opens the 3D view by the project browser: it holds both walls his page built from the drag.
// Then he goes back to the plan he had open.
const whPlan = await ben.locator('#browser [data-act="view"][aria-current="true"]').getAttribute('data-a');
check(whPlan !== null, `Ben's project browser marks the plan he has open (${whPlan})`);
await ben.click('#browser [data-act="go"][data-a="3d"]');
await ben.waitForSelector('#iso-canvas canvas');
await ben.waitForFunction((ids) => {
  const store = window.spare.three?.store;
  return ids.every((id) => store?.has(id) === true && store.slots(id).length > 0);
}, [layeredId, cornerId]);
await holds(ben, [layeredId, 'end', whEnd]);
await shot(ben, 'ben-wall-end-dragged-3d');
pass('Ben opens the 3D view, and it holds both walls as the drag left them');
await ben.click(`#browser [data-act="view"][data-a="${whPlan}"]`);
await ben.waitForSelector('#pv-canvas svg');
await ben.waitForFunction(() => window.spare.pending.length === 0);
await undoOnce(anna, 'wall.ends');
for (const page of [anna, ben]) {
  await asBefore(page, layeredId, firstBefore);
  await asBefore(page, cornerId, cornerBefore);
}
pass('her undo takes the drag back: both walls as they were, in both browsers');

await dragEnd(anna, layeredId, 0, [4500, 9500]);
const handleRefusal = `#pv-side [data-problem="grips:${layeredId}"]`;
await anna.waitForSelector(handleRefusal);
const handleWords = await anna.locator(handleRefusal).textContent();
check(
  handleWords.length > 0 && handleWords === (await anna.locator('#toast-m').textContent()) && (await recordOn(ben, layeredId)) === firstBefore,
  "a drag of its start past Ben's door is refused in the server's words, beside the wall's properties, and writes nothing",
);

const sideIs = (page, want) =>
  page.waitForFunction(([w, v]) => (window.spare.elements.get(w)?.el.props['wall.flipped'] ?? null) === v, [layeredId, want]);
const arrow = await boxOf(anna.locator(`${gripsOf(layeredId)} [data-wall-flip] polygon`).first(), 'a flip arrow');
await anna.mouse.click(arrow.x + arrow.width / 2, arrow.y + arrow.height / 2);
for (const page of [anna, ben]) await sideIs(page, 'yesno:yes');
pass("Anna clicks the flip arrows, and the wall flips about its line, in Ben's browser too");
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.keyboard.press(' ');
for (const page of [anna, ben]) await sideIs(page, 'yesno:no');
pass('and Space flips it back');
await undoOnce(anna, 'wall.flip');
await sideIs(anna, 'yesno:yes');
await undoOnce(anna, 'wall.flip');
for (const page of [anna, ben]) await asBefore(page, layeredId, firstBefore);
pass('two undos leave it as it was, in both browsers');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through the handles' edits matches the server's`);
}
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), layeredId);
pass('Anna lets go of the wall, and Ben sees it free');

