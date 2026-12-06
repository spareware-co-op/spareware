console.log('\n   Beams between columns, and along a grid line');
// Covers: app/tools/architecture/beam.js crates/construct-beams/
//   crates/construct-api/src/cloud/beams.rs crates/construct-regen/src/beams.rs
//   crates/construct-regen/src/beam_plan.rs crates/construct-regen/src/stand_in.rs
//   crates/construct-regen/src/pass_plan.rs
// Anna makes a level of her own (the beam deck, 50 m up, so its plan is clear ground whatever the
// sections before drew) and its plan, and both pages open it. Through the page's edit path she
// makes three grid lines one way and two the other, and a 400 by 400 column 3 m high at each of
// their six crossings. With the Beam tool she has the server make its default beam types, sets an
// offset of 3 m, and clicks by two crossings: the server holds the beam on the four grid lines,
// cut back to the columns' faces (3600 mm between columns 4 m apart), and both pages build it so
// and draw it dashed, as it is all above the plan's cut plane. Along a grid line one click places a
// beam in each of its two bays, one step: her undo takes both away and her redo puts both back.
// She picks her first beam and changes its type in the palette (both pages build it deeper), then
// deletes it from the palette and her undo puts it back. She deletes the grid line the bays stand
// on: both keep their places as points, and her palette says so; her undo puts the line and their
// place on it back. Ben only watches, so no claim of his is in her way. Grid lines are in every
// plan: the line the bays stand on, BmB, runs where no grid line of the sections before crosses it
// (the auto dimensions' run from y 1000 to 9000), so its only crossings are the beam deck's own.
{
const bmLevel = { level: 'BM-L', name: 'Beam deck', elevation: '50000 mm' };
const bmPlan = 'VP-bm';
const bmLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const bmGrids = [
  { grid: 'BM-1', name: 'Bm1', x0: '2000', y0: '-1000', x1: '2000', y1: '6000' },
  { grid: 'BM-2', name: 'Bm2', x0: '6000', y0: '-1000', x1: '6000', y1: '6000' },
  { grid: 'BM-3', name: 'Bm3', x0: '10000', y0: '-1000', x1: '10000', y1: '6000' },
  { grid: 'BM-A', name: 'BmA', x0: '1000', y0: '5000', x1: '11000', y1: '5000' },
  { grid: 'BM-B', name: 'BmB', x0: '1000', y0: '0', x1: '11000', y1: '0' },
];
const bmField = (key) => `#pv-side [data-key="beam-${key}"]`;
const bmView = () => asAnna('beams');
const bmRow = async (id) => (await bmView()).beams.find((b) => b.id === id);
const bmNew = (page, known) => page.evaluate((ids) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'beam' && !ids.includes(p.el.id)).map((p) => p.el.id).sort(), known);
const bmKnown = (page) => page.evaluate(() => [...window.spare.elements.keys()]);
const bmBounds = (page, id) =>
  page.evaluate((one) => {
    const { min, max } = window.spare.elements.get(one).shape.bounds;
    return [min[0], max[0], max[1] - min[1], max[2] - min[2]];
  }, id);
const bmLength = (row) => row?.quantities.find((q) => q.id === 'beam.length')?.shown;
const bmUndoable = (cmd) => anna.waitForFunction((want) => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === want, cmd);

// Each page back on the Architecture ribbon, on the beam deck's plan.
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), bmLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === bmLevel.level), 'the beam deck level is made');
await anna.evaluate(([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Beam deck plan', level }), [bmPlan, bmLevel.level]);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === bmPlan), "the beam deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(bmLeaf('Beam deck plan'));
  await page.waitForFunction((view) => window.spare.openView === view && window.spare.planLevel?.id === 'BM-L', bmPlan);
}
for (const args of bmGrids) await anna.evaluate((one) => window.spare.edit('grid.create', one), args);
for (const page of [anna, ben]) await page.waitForFunction((ids) => ids.every((id) => document.querySelector(`#pv-canvas g.datum.own[data-datum="${id}"]`)), bmGrids.map((g) => g.grid));
const bmColumns = [];
for (const first of ['BM-1', 'BM-2', 'BM-3']) for (const second of ['BM-A', 'BM-B']) bmColumns.push({ element: `BMC-${first.slice(3)}${second.slice(3)}`, name: `BmC${first.slice(3)}${second.slice(3)}`, first, second, cross: 0 });
await anna.evaluate((columns) => {
  window.spare.edit('column.defaults', {});
  window.spare.edit('column.place.grids', { type: 'column-concrete-400x400', level: 'BM-L', offset: '0', height: '3000 mm', turn: '0', columns });
}, bmColumns);
for (const page of [anna, ben]) await page.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), bmColumns.map((c) => c.element));
pass('Anna makes the beam deck, its plan, five grid lines and a column at each of their six crossings, and both pages have them');

// The Beam tool: the default types, then two clicks by two crossings.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:beam"]');
await anna.waitForSelector(bmField('defaults'));
check((await bmView()).types.length === 0, 'the model has no beam types yet, and the tool offers to add the default ones');
await anna.click(bmField('defaults'));
await anna.waitForSelector(`${bmField('type')} option[value="beam-concrete-300x600"]`, { state: 'attached' });
check(
  (await bmView()).types.length === 3 && (await anna.locator(`${bmField('type')} option`).count()) === 3,
  'the Beam tool has the server make its default beam types through the log, and offers them',
);
await anna.locator(bmField('offset')).fill('3000 mm');
await anna.locator(bmField('offset')).press('Enter');
const bmBefore = await bmKnown(anna);
await clickModel(anna, 2060, 5040);
await anna.waitForFunction(() => /Click where the beam ends/.test(document.querySelector('#pv-side [data-beam-from]')?.textContent ?? ''));
await clickModel(anna, 5950, 4970);
await ben.waitForFunction((known) => [...window.spare.elements.values()].some((p) => p.el.kind === 'beam' && !known.includes(p.el.id)), bmBefore);
const [bmFirst] = await bmNew(ben, bmBefore);
await until(() => bmRow(bmFirst), (row) => row?.state === 'built', 'the server builds the beam');
const bmFirstRow = await bmRow(bmFirst);
check(
  bmFirstRow.start.on === 'grids' && bmFirstRow.start.first === 'BM-1' && bmFirstRow.start.second === 'BM-A' &&
    bmFirstRow.end.on === 'grids' && bmFirstRow.end.first === 'BM-2' && bmFirstRow.end.second === 'BM-A' &&
    bmFirstRow.type === 'beam-concrete-300x600' && bmFirstRow.base.level === 'BM-L' && bmFirstRow.base.offset === '3000 mm',
  'the server holds the beam on the two crossings Anna clicked by, of the first type, 3000 mm above the beam deck',
);
check(bmLength(bmFirstRow) === '3600 mm', `the server cuts it back to the columns' faces: its cut length is ${bmLength(bmFirstRow)}`);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((id) => window.spare.elements.get(id)?.shape, bmFirst);
  const [x0, x1, across, deep] = await bmBounds(page, bmFirst);
  check(x0 === 2200 && x1 === 5800 && across === 300 && deep === 600, `${name}'s page builds it from face to face, 300 by 600: ${[x0, x1, across, deep]}`);
  await page.waitForSelector(`g.element[data-id="${bmFirst}"] .body.beam.beam-above`);
}
pass("both pages draw the beam dashed, as it is all above the plan's cut plane");
await shot(ben, 'ben-beam');

// Along a grid line: one click, a beam in each bay, one step.
await anna.locator(bmField('mode')).selectOption('line');
const bmBeforeLine = await bmKnown(anna);
await clickModel(anna, 3500, 0);
await ben.waitForFunction((known) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'beam' && !known.includes(p.el.id)).length === 2, bmBeforeLine);
const bmBays = await bmNew(ben, bmBeforeLine);
await until(async () => Promise.all(bmBays.map(bmRow)), (rows) => rows.every((r) => r?.state === 'built'), 'the server builds both bays');
const bmBayRows = await Promise.all(bmBays.map(bmRow));
check(
  JSON.stringify(bmBayRows.map((r) => [r.start.first, r.end.first, r.start.second, r.end.second, bmLength(r)]).sort()) ===
    JSON.stringify([['BM-1', 'BM-2', 'BM-B', 'BM-B', '3600 mm'], ['BM-2', 'BM-3', 'BM-B', 'BM-B', '3600 mm']]),
  'one click on a grid line places a beam in each of its two bays, crossing to crossing, each cut back to 3600 mm',
);
await bmUndoable('beam.place.grids');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((ids) => ids.every((id) => !window.spare.elements.has(id)), bmBays);
check((await bmView()).beams.every((b) => !bmBays.includes(b.id)), "Anna's one undo takes both bays away, in both pages and the server");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), bmBays);
pass("and her redo puts both back");

// Picked, its type changes in the palette; it is deleted from the palette and put back.
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
const bmFirstBox = await box(anna, bmFirst);
await anna.mouse.click(bmFirstBox.x + bmFirstBox.width / 2, bmFirstBox.y + bmFirstBox.height / 2);
// The palette is drawn at the pick; its ends come with the page's read of the beams and its
// quantities with its read of the beam's parameters, each answered after the pick: wait for both.
await anna.waitForSelector('#pv-side [data-beam-element] [data-beam-end="start"]');
await anna.waitForSelector('#pv-side [data-read-only="beam.length"]');
check(
  (await anna.locator('#pv-side [data-beam-end="start"]').textContent()) === 'Bm1 and BmA' &&
    (await anna.locator('#pv-side [data-read-only="beam.length"]').textContent()) === '3600 mm',
  "Anna's palette shows where the beam starts, by its grid lines, and its cut length",
);
await anna.locator(bmField('own-type')).selectOption('beam-concrete-400x800');
await until(() => bmRow(bmFirst), (row) => row?.type === 'beam-concrete-400x800' && row.state === 'built', 'the server changes the beam\'s type');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape && shape.bounds.max[2] - shape.bounds.min[2] === 800;
  }, bmFirst);
  const [x0, x1, across, deep] = await bmBounds(page, bmFirst);
  check(x0 === 2200 && x1 === 5800 && across === 400 && deep === 800, `${name}'s page builds it 400 by 800 from face to face: ${[x0, x1, across, deep]}`);
}
await anna.click(bmField('delete'));
await ben.waitForFunction((id) => !window.spare.elements.has(id), bmFirst);
check(!(await bmRow(bmFirst)), 'Delete beam in the palette takes it away, in both pages and the server');
await bmUndoable('beam.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.shape, bmFirst);
check((await bmRow(bmFirst))?.type === 'beam-concrete-400x800', "Anna's undo puts the beam back as it was");

// The grid line the bays stand on is deleted: they keep their places; the undo puts them back on it.
await anna.evaluate(() => window.spare.edit('grid.delete', { grid: 'BM-B' }));
await until(async () => Promise.all(bmBays.map(bmRow)), (rows) => rows.every((r) => r?.state === 'built' && r.released === 'grid BmB' && r.start.on === 'point' && r.end.on === 'point'), 'both bays let go of the deleted grid line');
for (const page of [anna, ben]) await page.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), bmBays);
const bmBayBox = await box(anna, bmBays[0]);
await anna.mouse.click(bmBayBox.x + bmBayBox.width / 2, bmBayBox.y + bmBayBox.height / 2);
await anna.waitForSelector('#pv-side [data-beam-released]');
check(
  /^An end stood on grid BmB, which was deleted\. It keeps its place as a point\.$/.test((await anna.locator('#pv-side [data-beam-released]').textContent()).trim()),
  "Anna's palette says the beam keeps its place as a point since its grid line was deleted",
);
await anna.keyboard.press('Escape');
await bmUndoable('grid.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(async () => Promise.all(bmBays.map(bmRow)), (rows) => rows.every((r) => r?.released === null && r.start.on === 'grids' && r.end.on === 'grids'), 'the undo puts the bays back on the grid line');
pass("Anna's undo of the grid line's deletion gives it back, and the beams' place on it");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the beams' included, matches the server's`);
}
// The beam deck stands 50 m up, in every 3D view's picture (a later section looks up from under a deck
// and wants nothing else of the model in the picture): the section deletes its beams and columns.
const bmMembers = [...(await bmNew(anna, bmBefore)), ...bmColumns.map((c) => c.element)];
for (const element of bmMembers) await anna.evaluate((id) => window.spare.edit('element.delete', { element: id }), element);
for (const page of [anna, ben]) {
  await page.waitForFunction((ids) => window.spare.pending.length === 0 && ids.every((id) => !window.spare.elements.has(id)), bmMembers);
}
pass(`the section deletes its ${bmMembers.length} beams and columns, and both pages hold them no more`);
// Grid lines are drawn in every plan: the section deletes its own, so the sections after it find
// their plans as they were.
for (const { grid } of bmGrids) await anna.evaluate((id) => window.spare.edit('grid.delete', { grid: id }), grid);
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (ids) => window.spare.pending.length === 0 && ids.every((id) => !document.querySelector(`#pv-canvas g.datum[data-datum="${id}"]`)),
    bmGrids.map((g) => g.grid),
  );
}
pass('the section deletes its grid lines, which every plan draws, and both pages draw them no more');
}
