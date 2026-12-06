console.log('\n   Object snaps, on the page');
// Covers: app/core/snaps.js app/core/registry.js app/core/plan.js app/tools/architecture/wall.js
//   crates/construct-shapes/src/snap.rs crates/construct-snap/ app/pkg/
// Anna makes a level of her own (the snap deck, 48 m up, so its plan holds no wall of an earlier
// section), its plan, and a wall 6 m long on it, east from (2000, 4000) to (8000, 4000); both pages
// open the plan. With the wall tool taken from the ribbon, the pointer a few pixels from the wall's
// east end: the plan draws the Endpoint mark there, named, before any click. Tab steps to the next
// snap offered there and back round. Her click there and one 2 m up make a wall from the first
// wall's end, exactly, 2000 mm long by the length increments. Typed SM, the next pick takes only a
// midpoint: a few pixels from the wall's middle the mark is the Midpoint, at (5000, 4000), and the
// wall she draws starts there. Typed SO, the next pick takes no snap: a click a few pixels from the
// end lands where the pointer is, on a grid step, not on the end. In the Snaps dialog she turns
// Endpoint off: near the end no endpoint is offered; Restore defaults turns it on again, and is
// greyed once every setting is the default.
const snLevel = { level: 'SN-L', name: 'Snap deck', elevation: '48000 mm' };
const snPlan = 'VP-sn';
const snMark = '#pv-canvas g.snap-mark';
// The new layered wall's start and end, in millimetres, as the server stored them.
const snEnds = (page, id) =>
  page.evaluate((w) => {
    const { args } = window.spare.elements.get(w).el.recipe;
    return [args.start, args.end].map((point) => point.map((v) => Number(String(v).split(':').pop()) / 6400));
  }, id);
const snNewWall = (page, before) =>
  page.waitForFunction(
    (was) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !was.includes(p.el.id))?.el.id,
    before,
  ).then((found) => found.jsonValue());
// The pointer `px` screen pixels east of a model point, moved there as a person moves it.
const snHover = async (x, y, px = 3) => {
  const [sx, sy] = await onScreen(anna, x, y);
  await anna.mouse.move(sx + px - 20, sy + 15);
  await anna.mouse.move(sx + px, sy, { steps: 4 });
  return [sx + px, sy];
};
const snMarkNow = () =>
  anna.evaluate((at) => {
    const mark = document.querySelector(at);
    return mark ? { kind: mark.dataset.snap, at: mark.dataset.at, name: mark.querySelector('.snap-name')?.textContent } : null;
  }, snMark);

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), snLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === snLevel.level), 'the snap deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Snap deck plan', level }),
  [snPlan, snLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === snPlan), "the snap deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Snap deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, snPlan);
}
await anna.evaluate((level) => {
  window.spare.edit('wall.draw', { element: 'W-sn', type: 'wall-concrete-200', level, start: ['2000', '4000'], end: ['8000', '4000'], height: '2700 mm' });
}, snLevel.level);
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.elements.get('W-sn')?.fill?.recipe?.args?.start);
await anna.waitForFunction(() => window.spare.pending.length === 0);

// The wall tool, from the ribbon: the Endpoint mark shows before any click.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector(wallTypeField);
await anna.locator(wallTypeField).selectOption({ label: 'Concrete 200' });
// The type list let go of, as a person's next move to the plan does, so keys typed reach the tool.
await anna.evaluate(() => document.activeElement?.blur());
const snAtEnd = await snHover(8000, 4000);
await anna.waitForSelector(`${snMark}[data-snap="end"]`);
const snEndMark = await snMarkNow();
check(
  snEndMark.at === '8000 4000' && snEndMark.name === 'Endpoint',
  `a few pixels from the wall's east end, the plan draws the Endpoint mark on it, named, before any click (${JSON.stringify(snEndMark)})`,
);
// Tab steps to the next snap offered where the pointer stands, and round again to the best.
const snOffered = await anna.evaluate(() => document.querySelector('#pv-canvas g.snap-mark')?.dataset.snap);
await anna.keyboard.press('Tab');
await anna.waitForFunction((at) => document.querySelector(at)?.dataset.snap !== 'end', snMark);
const snNext = await snMarkNow();
check(snNext !== null && snNext.kind !== snOffered, `Tab steps to the next snap offered there (${JSON.stringify(snNext)})`);
await anna.mouse.move(snAtEnd[0] + 1, snAtEnd[1]);
await anna.mouse.move(...snAtEnd);
await anna.waitForSelector(`${snMark}[data-snap="end"]`);
pass('a move of the pointer starts the round again at the best snap, the Endpoint');

// Her click on the mark and one 2 m up: the new wall starts at the first wall's end, exactly, and
// the length increments make it 2000 mm long, straight up.
const snBefore1 = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.mouse.click(...snAtEnd);
const [snUpX, snUpY] = await onScreen(anna, 8000, 6000);
await anna.mouse.move(snUpX + 2, snUpY - 2, { steps: 3 });
await anna.mouse.click(snUpX + 2, snUpY - 2);
const snFromEnd = await snNewWall(anna, snBefore1);
await ben.waitForFunction((id) => window.spare.elements.get(id), snFromEnd);
const snFromEndAt = await snEnds(anna, snFromEnd);
check(
  JSON.stringify(snFromEndAt) === '[[8000,4000],[8000,6000]]',
  `the wall drawn from the mark starts at the first wall's end exactly, and runs 2000 mm up by the increments (${JSON.stringify(snFromEndAt)})`,
);

// SM: only a midpoint for the next pick.
await anna.keyboard.type('sm');
await anna.waitForFunction(() => document.querySelector('#toast-m')?.textContent === 'Midpoint only for the next pick.');
const snAtMiddle = await snHover(5000, 4000);
await anna.waitForSelector(`${snMark}[data-snap="middle"]`);
const snMiddleMark = await snMarkNow();
check(snMiddleMark.at === '5000 4000' && snMiddleMark.name === 'Midpoint', `typed SM, the mark is the wall's Midpoint (${JSON.stringify(snMiddleMark)})`);
const snBefore2 = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.mouse.click(...snAtMiddle);
const [snDownX, snDownY] = await onScreen(anna, 5000, 2000);
await anna.mouse.move(snDownX, snDownY, { steps: 3 });
await anna.mouse.click(snDownX, snDownY);
const snFromMiddle = await snNewWall(anna, snBefore2);
const snFromMiddleAt = await snEnds(anna, snFromMiddle);
check(JSON.stringify(snFromMiddleAt[0]) === '[5000,4000]', `the wall drawn from it starts at the middle exactly (${JSON.stringify(snFromMiddleAt)})`);

// SO: no snap for the next pick. The click lands where the pointer is, a few pixels east of the end.
await anna.keyboard.type('so');
await anna.waitForFunction(() => document.querySelector('#toast-m')?.textContent === 'Snaps off for the next pick.');
const snBefore3 = await anna.evaluate(() => [...window.spare.elements.keys()]);
const snOff = await snHover(2000, 4000, 4);
check((await snMarkNow()) === null, 'typed SO, no mark shows near the west end');
const snPixel = await anna.evaluate(() => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a));
await anna.mouse.click(...snOff);
const [snFarX, snFarY] = await onScreen(anna, 2000, 1000);
await anna.mouse.move(snFarX, snFarY, { steps: 3 });
await anna.mouse.click(snFarX, snFarY);
const snFree = await snNewWall(anna, snBefore3);
const [[snFreeX, snFreeY]] = await snEnds(anna, snFree);
check(
  snFreeX !== 2000 && Math.abs(snFreeX - 2000 - 4 * snPixel) < 1.5 * snPixel && Math.abs(snFreeY - 4000) < 1.5 * snPixel && Math.abs(snFreeX * 6400 - Math.round(snFreeX * 6400)) < 1e-6,
  `the next click lands where the pointer is, on a grid step, not on the end (${snFreeX}, ${snFreeY}; ${snPixel} mm a pixel)`,
);

// The Snaps dialog: Endpoint turned off, then the defaults restored. Its ribbon button (Manage >
// Settings > Snaps) is the ribbon piece's; the page's act opens it.
await anna.evaluate(() => ACT.stacksnaps());
await anna.waitForSelector('#dlg-b [data-snap-kind="end"]');
check(
  (await anna.locator('#dlg-b [data-snap-kind]:not(:checked)').count()) === 0 &&
    (await anna.locator('#dlg-f [data-act="stacksnapsdefault"][disabled]').count()) === 1,
  'the Snaps dialog opens with every kind ticked, and Restore defaults greyed',
);
await anna.locator('#dlg-b [data-snap-kind="end"]').uncheck();
await anna.click('#dlg-f [data-act="stacksnapsapply"]');
await anna.waitForSelector('#dlg', { state: 'hidden' });
await snHover(8000, 4000);
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.mouse.move(...(await snHover(8000, 4000, 2)));
const snNoEnd = await snMarkNow();
check(snNoEnd === null || snNoEnd.kind !== 'end', `with Endpoint off, none is offered at the wall's end (${JSON.stringify(snNoEnd)})`);
await anna.evaluate(() => ACT.stacksnaps());
await anna.waitForSelector('#dlg-f [data-act="stacksnapsdefault"]:not([disabled])');
check(!(await anna.locator('#dlg-b [data-snap-kind="end"]').isChecked()), 'opened again, the dialog shows Endpoint off, and Restore defaults can be pressed');
await anna.click('#dlg-f [data-act="stacksnapsdefault"]');
await anna.waitForSelector('#dlg-f [data-act="stacksnapsdefault"][disabled]');
check(await anna.locator('#dlg-b [data-snap-kind="end"]').isChecked(), 'Restore defaults ticks Endpoint again, and is greyed');
await anna.click('#dlg-f [data-act="dgclose"]');
await anna.waitForSelector('#dlg', { state: 'hidden' });
await snHover(8000, 4000);
await anna.waitForSelector(`${snMark}[data-snap="end"]`);
pass('and the Endpoint mark shows at the end again');
await shot(anna, 'anna-object-snaps');
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
check((await anna.locator(snMark).count()) === 0, 'with the tool put down, no mark is left in the plan');
