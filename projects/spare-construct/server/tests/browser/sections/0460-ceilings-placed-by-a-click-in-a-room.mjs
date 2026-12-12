console.log('\n   Ceilings, placed by a click in a room');
// Covers: app/tools/architecture/ceiling.js app/tools/architecture/floor-type.js crates/construct-slabs/
//   crates/construct-api/src/cloud/ceilings.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Anna places a ceiling by a click inside the seed building's west half, in the Ceiling tool with a
// 600 by 1200 grid; Ben sees it drawn with its grid lines and the server's tile count, and the room
// under it takes its height from the ceiling (its volume falls). Anna sets the grid's angle and the
// ceiling's height in the palette, Ben sees both; a click where no walls close is refused in the
// server's words; Anna's delete and undo take it away and bring it back in both browsers; a fresh
// load agrees. Anna touches only the ceiling and Ben only looks.
const ceilingKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
// Where Anna clicks to place the ceiling, in the model's mm: inside the room placed at that point.
const ceilingAt = [3000, 4000];
// The room the ceiling is placed in: the one placed at that point (its recipe's `at`), not the first
// room Anna's page holds, whose order is the order her page took them in (a page loaded afresh, as
// after a saved state is restored, takes them in another order than one that saw them placed).
const ceilingRoomAt = (at) =>
  [...window.spare.elements.values()].find(
    (p) => p.el.kind === 'room' && (p.el.recipe?.args?.at ?? []).map((v) => Number(String(v).split(':').pop()) / 6400).join() === at.join(),
  )?.el.id;
let ceilingRoom = null;
const ceilingRoomVolume = async () => {
  const view = await asAnna(`parameters/${ceilingRoom}`);
  return view.parameters.find((p) => p.id === 'room.volume')?.shown;
};
const volumeNumber = (text) => Number.parseFloat(text);
await toArchitecture(anna);
await toArchitecture(ben);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
ceilingRoom = await anna.waitForFunction(ceilingRoomAt, ceilingAt).then((found) => found.jsonValue());
const ceilingRoomBefore = await ceilingRoomVolume();
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:ceiling"]');
await anna.waitForSelector('#pv-side select[data-key="ceiling-type"]');
const ceilingTypeList = await asAnna('ceiling-types');
check(
  ['ceiling-plaster-13', 'ceiling-plaster-13-timber-45', 'ceiling-suspended-tile-15'].every((id) => ceilingTypeList.types.some((t) => t.id === id)),
  "the Ceiling tool lists the model's ceiling types, the defaults made through the log",
);
await anna.locator('#pv-side input[data-key="ceiling-offset"]').fill('2000 mm');
await anna.locator('#pv-side input[data-key="ceiling-offset"]').press('Enter');
await anna.locator('#pv-side select[data-key="ceiling-grid-on"]').selectOption('yes');
await anna.waitForSelector('#pv-side input[data-key="ceiling-tool-width"]');

// A click where no walls close: refused in the server's words, nothing made.
const ceilingCanvas = await boxOf(anna.locator('#pv-canvas svg'), 'the drawing');
await anna.mouse.click(ceilingCanvas.x + 30, ceilingCanvas.y + 30); // the plan's far corner, where no walls close
await anna.waitForFunction(() => /No closed loop of walls/.test(document.querySelector('#pv-side')?.textContent ?? ''));
check(
  (await anna.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'ceiling').length)) === 0,
  'a click where no walls close is refused in the server’s words, and no ceiling is made',
);

// A click inside the room.
const ceilingClick = await onPlan(anna, ...ceilingAt);
await anna.mouse.click(ceilingClick.x, ceilingClick.y);
const ceilingOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.kind === 'ceiling' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(ceilingOf, ceilingKnown);
const ceilingId = await ben.evaluate(ceilingOf, ceilingKnown);
const ceilingRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, ceilingId);
check(
  ceilingRecord.recipe.op === 'ceiling' &&
    ceilingRecord.recipe.args.grid.width === 600 * 6400 &&
    ceilingRecord.recipe.args.grid.depth === 1200 * 6400 &&
    ceilingRecord.recipe.args.grid.angle === 0 &&
    ceilingRecord.props['@level.offset'] === `length:q0:${2000 * 6400}`,
  "the ceiling Anna places is in Ben's browser: its outline found in the room, 2000 mm over its level, a 600 by 1200 grid at 0 degrees",
);
for (const page of [anna, ben]) {
  await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
  await page.waitForSelector(`#pv-canvas path[data-ceiling-grid-lines="${ceilingId}"]`);
}
pass("both browsers draw the ceiling over its room, with its grid lines");
const ceilingTiles = async (want) => {
  const view = await until(
    () => asAnna(`parameters/${ceilingId}`),
    (read) => read.parameters?.some((p) => p.id === 'ceiling.tiles') && (want === undefined || read.parameters.find((p) => p.id === 'ceiling.tiles').shown === want),
    'the server counts the ceiling’s tiles',
  );
  return view.parameters.find((p) => p.id === 'ceiling.tiles').shown;
};
const tilesFirst = await ceilingTiles();
check(/^[0-9]+$/.test(tilesFirst) && Number(tilesFirst) > 0, `the server counts the grid's tiles over the ceiling, ${tilesFirst}`);
const ceilingRoomAfter = await until(ceilingRoomVolume, (v) => v && volumeNumber(v) < volumeNumber(ceilingRoomBefore), `the room under the ceiling (${ceilingRoom}) takes its height from it`);
pass(`the room under it is bounded by the ceiling: its volume falls from ${ceilingRoomBefore} to ${ceilingRoomAfter}`);
await shot(ben, 'ben-ceiling');

// Anna picks it and changes its grid angle and its height in the palette.
await anna.keyboard.press('Escape');
// Its edge is what picks it (its fill takes no click, so the room under it stays pickable): a click
// just inside the outline's top edge, 2 px under it on the screen.
const ceilingEdge = await onPlan(anna, 3400, 225);
await anna.mouse.click(ceilingEdge.x, ceilingEdge.y + 2);
await anna.waitForSelector('#pv-side [data-ceiling-element]');
await anna.waitForFunction(
  (want) => document.querySelector('#pv-side [data-read-only="ceiling.tiles"]')?.textContent === want,
  tilesFirst,
);
pass("Anna's palette shows the ceiling's tiles read-only, the same as the server's");
const ceilingAngle = '#pv-side input[data-key="ceiling-grid-angle"]';
await anna.locator(ceilingAngle).fill('90');
await anna.locator(ceilingAngle).press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.grid?.angle === 90, ceilingId);
pass("Anna turns the grid to 90 degrees, and Ben's browser has it");
const ceilingHeight = '#pv-side input[aria-label="Height Offset From Level"]';
await anna.locator(ceilingHeight).fill('1800 mm');
await anna.locator(ceilingHeight).press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@level.offset'] === `length:q0:${1800 * 6400}`, ceilingId);
const ceilingLower = await until(ceilingRoomVolume, (v) => v && volumeNumber(v) < volumeNumber(ceilingRoomAfter), 'the room follows the ceiling down');
pass(`Anna lowers the ceiling to 1800 mm, and the room under it follows: ${ceilingLower}`);

// Edit Type on the ceiling (piece A301): Type Properties and Edit Assembly as a floor type's, its
// family Compound Ceiling, with no structural deck and no variable layer. Its type here is one
// plaster layer, all core: she ticks Structural Material on it, and her undo takes it back.
const ceilingType = ceilingRecord.props['@type'];
const ceilingTitle = (title) => anna.waitForFunction((want) => !document.querySelector('#dlg').hidden && document.querySelector('#dlg-h')?.textContent === want, title);
const ceilingListed = async () => (await asAnna('ceiling-types')).types.find((t) => t.id === ceilingType);
await anna.waitForSelector('#pv-side [data-act="stackedittype"]');
await anna.click('#pv-side [data-act="stackedittype"]');
await ceilingTitle('Type Properties');
check(
  (await anna.locator('.wall-tp table.props').first().textContent()).includes('System Family: Compound Ceiling') &&
    (await anna.locator('[data-key="floortp-structural"]').textContent()) === '',
  "Edit Type on the ceiling opens Type Properties of System Family: Compound Ceiling; no layer gives its structural material yet",
);
await anna.click('[data-act="stackfloortpstructure"]');
await ceilingTitle('Edit Assembly');
const ceilingCells = await anna.$$eval('.wall-ea-layers tr', (rows) =>
  rows.slice(1).map((row) => row.querySelector('select[data-chg="flooreafunction"]')?.selectedOptions[0].textContent ?? row.cells[1].textContent));
check(
  (await anna.locator('[data-floor-assembly]').textContent()).includes('Compound Ceiling') &&
    JSON.stringify(ceilingCells) === JSON.stringify(['Core Boundary', 'Finish 1', 'Core Boundary']) &&
    (await anna.locator('.wall-ea-layers option[value="structural_deck"]').count()) === 0 &&
    (await anna.locator('.wall-ea-layers tr:nth-child(3) input[aria-label="Variable"]').isDisabled()) &&
    (await anna.locator('.wall-ea-layers tr:nth-child(3) input[aria-label="Wraps"]').isDisabled()),
  `its Edit Assembly: Family Compound Ceiling, the plaster between the core boundaries (${JSON.stringify(ceilingCells)}), no Structural Deck, Variable and (in the core) Wraps greyed`,
);
await anna.locator('.wall-ea-layers tr:nth-child(3) input[aria-label="Structural Material"]').check();
await anna.click('[data-act="stackflooreaok"]');
await ceilingTitle('Type Properties');
const ceilingPlasterId = (await ceilingListed()).layers[0].material;
const ceilingPlaster = (await asAnna('ceiling-types')).materials.find((m) => m.id === ceilingPlasterId);
check(
  (await anna.locator('[data-key="floortp-structural"]').textContent()) === (ceilingPlaster?.name ?? ''),
  `the plaster now gives the structural material (${ceilingPlaster?.name})`,
);
await anna.click('[data-act="stackfloortpok"]');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'ceiling.type.layers' && window.spare.pending.length === 0);
check((await ceilingListed()).layers[0].structural === true, "the server's ceiling type keeps it, in one step");
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo' && window.spare.pending.length === 0);
check(!(await ceilingListed()).layers[0].structural, 'her undo takes it back');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), ceilingId);

// Delete and undo, in both browsers.
await anna.mouse.click(ceilingEdge.x, ceilingEdge.y + 2);
await anna.waitForSelector('#pv-side [data-ceiling-element]');
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"]`, { state: 'detached' });
await until(ceilingRoomVolume, (v) => v === ceilingRoomBefore, 'the room is as tall as it was without the ceiling');
pass('Anna deletes the ceiling and it goes in both browsers; the room is its old height again');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.delete');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
await until(ceilingRoomVolume, (v) => v === ceilingLower, 'the room is bounded by the ceiling again');
pass('her undo brings the ceiling back in both browsers, and the room is under it again');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A fresh load agrees.
const ceilingFresh = await signIn('anna');
await ceilingFresh.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
await ceilingFresh.waitForSelector(`#pv-canvas path[data-ceiling-grid-lines="${ceilingId}"]`);
pass('a fresh load draws the ceiling and its grid as the open pages do');
await ceilingFresh.context().close();
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the ceiling's included, matches the server's`);
}

