console.log('\n   A ceiling sloped by a slope arrow');
// Covers: app/tools/architecture/ceiling-slope.js app/tools/architecture/ceiling.js crates/construct-slabs/
//   crates/construct-api/src/cloud/ceilings.rs crates/construct-regen/src/levels.rs crates/construct-regen/src/rooms.rs
//   crates/construct-rooms/src/error.rs
// A ceiling sloped as a floor is (piece A172, plan job 28.12). On Level 1 a plain ceiling, 3 m by
// 1.8 m, 2700 mm up, is made; Anna picks it, and its palette's Slope part says it is flat. With the
// underside's heights 0 at the tail and 300 mm at the head, she draws the arrow by two clicks across
// it: both pages' records hold the arrow, the part says "0 mm to 300 mm", the plan draws the arrow,
// and the server's rows give the exposed face's highest point, 300 mm. Clear slope takes it off in
// both pages, and the ceiling is deleted again so the plan ends as it began.
{
  for (const page of [anna, ben]) {
    await page.click('#b-disc');
    await page.click('#disc-menu [data-a="architecture"]');
    await page.waitForSelector('#browser [data-act="view"][data-a="l1"]');
    await page.click('#browser [data-act="view"][data-a="l1"]');
    await page.waitForFunction(() => window.spare.level === '1');
  }
  await anna.evaluate(() => ACT.seltool());
  const slRing = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
  await anna.evaluate(
    (ring) =>
      window.spare.edit('ceiling.create', {
        element: 'C-sl',
        type: 'ceiling-plaster-13',
        level: '1',
        offset: '2700 mm',
        boundary: { outer: ring.map(([x, y]) => ({ at: [`${x} mm`, `${y} mm`] })) },
      }),
    slRing,
  );
  for (const page of [anna, ben]) await page.waitForFunction(() => Boolean(window.spare.elements.get('C-sl')?.fill), null, { timeout: 30000 });
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  pass('a plain ceiling, 3 m by 1.8 m, 2700 mm up, is made on Level 1, and both pages have it');
  await anna.evaluate(() => select('C-sl'));
  await anna.waitForSelector('#pv-side [data-ceiling-slope-part]');
  check((await anna.locator('#pv-side [data-ceiling-slope-now]').textContent()) === 'Flat', "the ceiling's palette has a Slope part, and it says the ceiling is flat");

  // The arrow drawn across the ceiling, along x, with the underside 0 at the tail and 300 mm at the head.
  await anna.locator('#pv-side [data-key="ceiling-slope-atTail"]').fill('0 mm');
  await anna.locator('#pv-side [data-key="ceiling-slope-atTail"]').press('Enter');
  await anna.locator('#pv-side [data-key="ceiling-slope-atHead"]').fill('300 mm');
  await anna.locator('#pv-side [data-key="ceiling-slope-atHead"]').press('Enter');
  await anna.click('#pv-side [data-act="stackceilingslopepick"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="tail"]');
  await clickModel(anna, 7000, -1400);
  await anna.waitForSelector('#pv-side [data-ceiling-pick="head"]');
  await clickModel(anna, 10000, -1400);
  const slSlope = (page) =>
    page.evaluate(() => {
      const slope = window.spare.elements.get('C-sl')?.el.recipe.args.slope;
      const mm = (v) => Number(String(v).split(':').pop()) / 6400;
      return slope ? { tail: slope.tail.map(mm), head: slope.head.map(mm), atTail: mm(slope.at_tail), atHead: mm(slope.at_head) } : null;
    });
  for (const page of [anna, ben]) {
    await page.waitForFunction(() => Boolean(window.spare.elements.get('C-sl')?.el.recipe.args.slope), null, { timeout: 30000 });
  }
  const slHeld = [await slSlope(anna), await slSlope(ben)];
  check(
    slHeld.every((s) => JSON.stringify(s) === JSON.stringify({ tail: [7000, -1400], head: [10000, -1400], atTail: 0, atHead: 300 })),
    `both pages' records hold the arrow from (7000, -1400) to (10000, -1400), 0 mm at its tail and 300 mm at its head (${JSON.stringify(slHeld)})`,
  );
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-ceiling-slope-now]')?.textContent === '0 mm to 300 mm');
  pass('the Slope part says it now runs 0 mm to 300 mm');
  for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas [data-ceiling-slope="C-sl"]', { state: 'attached' });
  pass('both plans draw the ceiling’s arrow');
  const slHighest = await until(
    () => asAnna('parameters/C-sl'),
    (view) => Boolean(view.parameters?.find((p) => p.id === 'ceiling.highest')?.shown),
    "the server lists the sloped ceiling's highest point",
  );
  const slShown = slHighest.parameters.find((p) => p.id === 'ceiling.highest').shown;
  check(/^300(\.0+)? ?mm$/.test(slShown), `the server's rows give the exposed face's highest point, 300 mm above its height (${slShown})`);

  // Clear slope takes it off in both pages.
  await anna.click('#pv-side [data-act="stackceilingslopeclear"]');
  for (const page of [anna, ben]) {
    await page.waitForFunction(() => window.spare.elements.get('C-sl')?.el.recipe.args.slope === undefined, null, { timeout: 30000 });
  }
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-ceiling-slope-now]')?.textContent === 'Flat');
  pass('Clear slope takes the arrow off, in both pages, and the part says flat again');

  // The ceiling deleted, so the plan ends as it began.
  await anna.evaluate(() => ACT.stackdelete());
  for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('C-sl'), null, { timeout: 30000 });
  pass('the ceiling is deleted again, in both pages');
}
