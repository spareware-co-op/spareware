console.log('\n   Wall joins and wrapping');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
//   app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   app/tools/modify/wall-end-marks.js
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna's undo of the drag puts the corner wall back, and the first wall's end with it. A corner with
// no choice is a butt, the wall there first running through (piece A259, the other program's
// default join), and a joint's choice is kept by the wall of the lower ID: she picks that wall, its
// palette shows the butt and the first wall running through, and she makes the joint a mitre: both
// pages take the server's new filling of both walls. She lets go of it by clicking off, and Ben
// picks the same wall: he sees the mitre, and its type wrapping nothing at its ends, it has no
// wrapping of its own to show, in the palette or by its ends (the marks are 0145's). He makes it a
// butt again, then switches which wall runs through: Anna's page takes each. Every body both pages built matches the server's, and a
// fresh load holds what the server has. Nobody changes what the other touched in the last 30 s.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.drag');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await bothTake(layeredId, cornered, 'her undo puts the corner wall back, and both pages take the first wall at the corner again');
// The drag is one step: both pages hold the corner wall where it stood before the drag, and her next
// undo is the drawing of that wall, not another part of the drag.
for (const page of [anna, ben]) {
  await page.waitForFunction(
    ([id, was]) => JSON.stringify([[window.spare.elements.get(id)?.el.recipe.args.start, window.spare.elements.get(id)?.el.recipe.args.end]]) === was,
    [cornerId, cornerBeforeDrag],
  );
}
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo');
check(
  (await anna.evaluate(() => window.spare.steps.undo?.cmd)) === 'wall.draw',
  'one undo takes the whole drag back: both pages draw the corner wall where it stood, and her next undo is the drawing of it',
);
const keeperWall = layeredId < cornerId ? layeredId : cornerId;
const otherWall = keeperWall === layeredId ? cornerId : layeredId;
const jointOn = (page, [id, other]) =>
  page.evaluate(([w, o]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.joining?.with?.[o] ?? null), [id, other]);
const bothHold = async (want, label) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(
      ([w, o, text]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.joining?.with?.[o] ?? null) === text,
      [keeperWall, otherWall, want],
    );
  }
  pass(label);
};
// A person picks a wall on the wall itself, clear of what it hosts and of the wall it meets: the
// middle of the first wall is where Ben's door stands (he placed it there by its middle), so the
// click goes to the first point along the wall's line where the wall is what the plan shows on top.
// The keeper is the wall of the lower ID, and IDs are random, so it is either wall.
const pickWall = async (page, id) => {
  const at = await box(page, id);
  const across = at.width >= at.height;
  const along = [0.25, 0.75, 0.4, 0.6].map((share) =>
    across ? [at.x + at.width * share, at.y + at.height / 2] : [at.x + at.width / 2, at.y + at.height * share],
  );
  const onIt = await page.evaluate(
    ([w, points]) => points.find(([x, y]) => document.elementFromPoint(x, y)?.closest('[data-id]')?.dataset.id === w),
    [id, along],
  );
  if (!onIt) throw new Error(`FAILED: no point along ${id} shows the wall itself`);
  await page.mouse.click(onIt[0], onIt[1]);
  await page.waitForSelector(`#pv-side [data-joins="${id}"] [data-joint]`);
};
await anna.keyboard.press('Escape');
await pickWall(anna, keeperWall);
const throughAtCorner = JSON.parse(await filledByServer(keeperWall)).args.joins?.through?.[otherWall];
const throughShown = anna.locator(`#pv-side [data-joins="${keeperWall}"] [data-through]`);
check(
  (await anna.locator(`#pv-side select[data-joint="${otherWall}"]`).inputValue()) === 'butt' &&
    throughAtCorner === layeredId &&
    (await throughShown.getAttribute('data-through')) === layeredId &&
    (await throughShown.textContent()) === `${await anna.evaluate((id) => window.spare.elements.get(id)?.el.name, layeredId)} runs through`,
  `Anna's palette shows the joint as the rule makes it: a butt, the first wall (there first) running through, as the server works it (the ${keeperWall === layeredId ? 'first' : 'corner'} wall keeps it)`,
);
await anna.locator(`#pv-side select[data-joint="${otherWall}"]`).selectOption('mitre');
await bothHold(JSON.stringify({ kind: 'mitre' }), 'Anna makes the joint a mitre, and both pages hold it on the wall that keeps it');
const mitred = await until(
  async () => await filledByServer(layeredId),
  (text) => text !== cornered,
  'the server works the mitre',
);
check(
  JSON.parse(mitred).args.joins?.through?.[cornerId] === undefined,
  "the mitre has no wall running through in the server's filling",
);
await bothTake(layeredId, mitred, "both pages take the server's filling of the first wall at the mitre");
await bothTake(cornerId, await filledByServer(cornerId), 'and of the corner wall');
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', keeperWall);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), keeperWall);
pass('Anna lets go of the wall, and Ben sees it free');

await ben.keyboard.press('Escape');
await pickWall(ben, keeperWall);
check(
  (await ben.locator(`#pv-side select[data-joint="${otherWall}"]`).inputValue()) === 'mitre' &&
    (await ben.locator(`#pv-side [data-joins="${keeperWall}"] [data-through]`).count()) === 0,
  "Ben's palette shows the joint as Anna made it: a mitre, no wall running through",
);
await ben.waitForSelector(`#pv-canvas g.wall-grips[data-grips="${keeperWall}"] [data-wall-end="1"]`);
check(
  (await ben.locator('#pv-side [data-wall-wrap]').count()) === 0 &&
    (await ben.locator('#pv-canvas g.wall-marks [data-wall-wrap-end]').count()) === 0,
  "its type wrapping nothing at its ends, Ben's page shows no wrapping of the wall's own: none in its palette, no mark by its ends",
);
await ben.locator(`#pv-side select[data-joint="${otherWall}"]`).selectOption('butt');
await bothHold(JSON.stringify({ first: keeperWall, kind: 'butt' }), 'Ben makes the joint a butt, the wall he picked running through, and both pages hold it on the wall that keeps it');
const butted = await until(
  async () => await filledByServer(layeredId),
  (text) => text !== mitred,
  'the server works the butt',
);
await bothTake(layeredId, butted, "both pages take the server's filling of the first wall at the butt");
await bothTake(cornerId, await filledByServer(cornerId), 'and of the corner wall');
await ben.locator(`#pv-side [data-act="stackjointswitch"][data-joint="${otherWall}"]`).click();
await bothHold(JSON.stringify({ first: otherWall, kind: 'butt' }), 'Ben switches which wall runs through, and both pages hold it');
const switched = await until(
  async () => await filledByServer(layeredId),
  (text) => text !== butted,
  'the server works the switched butt',
);
await bothTake(layeredId, switched, "both pages take the first wall as the switched joint shapes it");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built at the chosen joints matches the server's`);
}
const freshJoins = await signIn('anna');
await freshJoins.waitForFunction((id) => window.spare.elements.get(id)?.fill, layeredId);
check(
  (await filledOnPage(freshJoins, layeredId)) === switched &&
    (await jointOn(freshJoins, [keeperWall, otherWall])) === JSON.stringify({ first: otherWall, kind: 'butt' }),
  'a fresh load holds the joint and the first wall as the server has them now',
);
await freshJoins.context().close();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), keeperWall);
pass('Ben lets go of the wall, and Anna sees it free');

const viewer = await signIn('anna', '**/shapes/**');
await viewer.waitForSelector('g.element[data-id="D-101"] .body');
check(await viewer.evaluate(() => window.spare.viewing), "a browser that can't build still draws the stored shapes");
await drag(viewer, 'D-101', 80, 0, 5);
await viewer.mouse.up();
check(
  (await viewer.evaluate(() => window.spare.pending.length)) === 0,
  'and sends no edits: it is a viewer',
);

