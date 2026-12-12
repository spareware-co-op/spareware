console.log('\n   The right-click menu on a wall');
// Covers: app/core/menu.js /design/ribbon/ribbon.js app/tools/modify/wall-grips.js app/core/selection.js
//   app/core/nav2d.js app/core/registry.js crates/construct-walls/src/joins/mod.rs
//   crates/construct-api/src/cloud/walls.rs app/tools/modify/wall-end-marks.js
// Anna picks the first wall and right-clicks its end dot at the corner: the other program's menu in
// its words, Cancel first, then the wall's own rows (Disallow Join, its J underlined, Change wall's
// orientation, Select Joined Elements), then Select Previous and Delete, then the zoom rows. She
// presses J: joins are not allowed at that end, in both browsers; the corner wall still joins the
// first, stopping on its face, and the first no longer joins it there. The same dot's menu now
// offers Allow Join: she clicks it, and the end joins again. Her undo disallows them there again, and
// a T by that end on the wall's exterior side offers Allow Join, as the other program's (read 12 Dec
// 2026): she clicks it, and the end joins again. Two more undos leave the wall as it was.
// The ribbon drawn again while the menu is open, as an edit arriving draws it, leaves the menu open
// and working: Select Joined Elements then chooses the corner wall alone, and Cancel lets go of it.
// Ben touches none of it.
const menuShown = '.rb-menu[role="menu"]';
const rowsShown = (page) =>
  page
    .locator(`${menuShown} [role="menuitem"]`)
    .evaluateAll((rows) => rows.map((row) => `${row.getAttribute('aria-disabled') === 'true' ? '(greyed) ' : ''}${row.textContent.trim()}`));
const joinsOf = (page, id) => page.evaluate((w) => window.spare.elements.get(w)?.fill?.recipe?.args?.joins?.with ?? [], id);
const disallowedAt = (page, want) =>
  page.waitForFunction(
    ([w, text]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.joining?.disallow ?? []) === text,
    [layeredId, JSON.stringify(want)],
  );
const rightClickEnd = async (page, end) => {
  const dot = await boxOf(page.locator(`${gripsOf(layeredId)} [data-wall-end="${end}"]`), `${layeredId}'s end dot`);
  await page.mouse.click(dot.x + dot.width / 2, dot.y + dot.height / 2, { button: 'right' });
  await page.waitForSelector(menuShown);
};
const chosenNow = (page) => page.evaluate(() => (S.sel ? (window.spare.selection.includes(S.sel) ? [...window.spare.selection] : [S.sel]) : []).sort().join());
const wallAsItWas = await recordOn(anna, layeredId);
// The corner wall first, so Select Previous has something to choose again.
await pickWall(anna, cornerId);
await pickWall(anna, layeredId);
await anna.waitForSelector(`${gripsOf(layeredId)} [data-wall-end="1"]`);
await anna.waitForFunction(() => window.spare.pending.length === 0);
await rightClickEnd(anna, 1);
const rows = await rowsShown(anna);
check(
  JSON.stringify(rows) ===
    JSON.stringify([
      'Cancel',
      'Disallow Join',
      "Change wall's orientation",
      'Select Joined Elements',
      'Select Previous',
      'Delete',
      'Zoom In Region',
      'Zoom Out (2x)',
      'Zoom To Fit',
      'Previous Pan/Zoom',
    ]),
  `Anna right-clicks the wall's end dot at the corner: the other program's menu in its words (${rows.join(' | ')})`,
);
check(
  (await anna.locator(`${menuShown} [role="separator"]`).count()) === 3 &&
    (await anna.locator(`${menuShown} [role="menuitem"]:has-text("Disallow Join") u`).textContent()) === 'J',
  'a line between each group, and the J of Disallow Join underlined',
);
await shot(anna, 'anna-wall-end-menu');
check((await joinsOf(anna, layeredId)).includes(cornerId), 'before: the wall is joined with the corner wall');
await anna.keyboard.press('j');
for (const page of [anna, ben]) await disallowedAt(page, ['end']);
check((await anna.locator(menuShown).count()) === 0, 'she presses J: the menu closes');
pass('and joins are not allowed at that end, in both browsers');
await ben.waitForFunction(([w, c]) => !(window.spare.elements.get(w)?.fill?.recipe?.args?.joins?.with ?? []).includes(c), [layeredId, cornerId]);
check(
  (await joinsOf(ben, cornerId)).includes(layeredId) && !(await joinsOf(ben, layeredId)).includes(cornerId),
  "the corner wall still joins it, stopping on its face, and it no longer joins the corner wall there",
);
await anna.waitForFunction(() => window.spare.pending.length === 0);
await rightClickEnd(anna, 1);
check((await rowsShown(anna))[1] === 'Allow Join', 'the same dot now offers Allow Join');
await anna.click(`${menuShown} [role="menuitem"]:has-text("Allow Join")`);
for (const page of [anna, ben]) await disallowedAt(page, []);
pass('she clicks it, and the end joins again, in both browsers');
await undoOnce(anna, 'wall.join.end');
for (const page of [anna, ben]) await disallowedAt(page, ['end']);
const teeShown = `#pv-canvas g.wall-marks[data-grips="${layeredId}"] [data-wall-join-end="end"]`;
await anna.waitForSelector(teeShown);
const centreOf = async (locator, what) => {
  const box = await boxOf(locator, what);
  return [box.x + box.width / 2, box.y + box.height / 2];
};
const startDot = await centreOf(anna.locator(`${gripsOf(layeredId)} [data-wall-end="0"]`), 'its start dot');
const endDot = await centreOf(anna.locator(`${gripsOf(layeredId)} [data-wall-end="1"]`), 'its end dot');
const flipAt = await centreOf(anna.locator(`${gripsOf(layeredId)} [data-wall-flip]`), 'its flip arrows');
const teeAt = await centreOf(anna.locator(teeShown), 'the Allow Join mark');
const sideOf = (p) => Math.sign((endDot[0] - startDot[0]) * (p[1] - startDot[1]) - (endDot[1] - startDot[1]) * (p[0] - startDot[0]));
const apart = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
check(
  (await anna.locator('#pv-canvas g.wall-marks [data-wall-join-end]').count()) === 1 &&
    sideOf(flipAt) !== 0 &&
    sideOf(teeAt) === sideOf(flipAt) &&
    apart(teeAt, endDot) < apart(teeAt, startDot),
  "her undo disallows joins there again: a T by that end, on the wall's exterior side, offers Allow Join",
);
await anna.mouse.click(...teeAt);
for (const page of [anna, ben]) await disallowedAt(page, []);
await anna.waitForFunction(() => !document.querySelector('#pv-canvas g.wall-marks [data-wall-join-end]'));
pass('she clicks it: the end joins again in both browsers, and the T is gone');
await undoOnce(anna, 'wall.join.end');
for (const page of [anna, ben]) await disallowedAt(page, ['end']);
await undoOnce(anna, 'wall.join.end');
for (const page of [anna, ben]) await asBefore(page, layeredId, wallAsItWas);
pass('two more undos leave the wall as it was, in both browsers');

await anna.waitForFunction(([w, c]) => (window.spare.elements.get(w)?.fill?.recipe?.args?.joins?.with ?? []).includes(c), [layeredId, cornerId]);
await rightClickEnd(anna, 0);
check((await rowsShown(anna))[1] === 'Disallow Join', 'at its other end the menu offers Disallow Join there');
// An edit arriving, from anyone, draws the ribbon again while the menu is open (the two undos just now
// did, late): the menu stays open and its rows still run, as the other program's stays open.
await anna.evaluate(() => renderRibbon());
check((await anna.locator(menuShown).count()) === 1, 'the ribbon drawn again while the menu is open, as an edit arriving draws it, leaves the menu open');
await anna.click(`${menuShown} [role="menuitem"]:has-text("Select Joined Elements")`);
await anna.waitForFunction(
  (c) => (S.sel ? (window.spare.selection.includes(S.sel) ? [...window.spare.selection] : [S.sel]) : []).sort().join() === c,
  cornerId,
);
pass('Select Joined Elements chooses the corner wall alone');
const empty = await onPlan(anna, 1000, 1000);
await anna.mouse.click(empty.x, empty.y, { button: 'right' });
await anna.waitForSelector(menuShown);
await anna.click(`${menuShown} [role="menuitem"]:has-text("Cancel")`);
await anna.waitForFunction(() => !S.sel && window.spare.selection.length === 0);
check((await chosenNow(anna)) === '', 'and Cancel lets go of it, as Esc does');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through the menu's edits matches the server's`);
}
