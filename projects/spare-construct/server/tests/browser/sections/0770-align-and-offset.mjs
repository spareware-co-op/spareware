console.log('\n   Align and offset');
// Covers: app/tools/modify/align.js app/tools/modify/offset.js app/tools/modify/lines.js
//   app/tools/modify/common.js app/tools/annotate/detail.js crates/construct-modify/src/align.rs
//   crates/construct-api/src/cloud/modify.rs
// Anna draws a wall and two grid lines in clear ground at the right of the plan, one along the
// wall and one across it. With Align, preferring wall centres, she clicks the grid along the wall,
// then the wall: its centre lands on the grid line, in Ben's browser too, and one undo takes it
// back. Preferring faces, the face she clicks nearer lands on the grid instead; undone. A grid
// across the reference is turned away in words. With Offset, 500 mm and Copy on, a click on one
// side of the wall makes a copy 500 mm to that side; with Copy off, a click beside the grid along
// the wall moves it 1 m to that side. Every body is the server's in both browsers.
// The Architecture discipline and tab, on Level 1's plan (an earlier section deleted the seed's
// door that `toArchitecture` waits for, so this does not use it).
for (const page of [anna, ben]) {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.click('#browser [data-act="view"][data-a="l1"]');
  await page.waitForSelector('#browser [data-act="view"][data-a="l1"][aria-current="true"]');
  await page.waitForSelector('#pv-canvas svg');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
}
await anna.keyboard.press('Escape');
const aoKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const aoDatums = (page) => page.evaluate(() => [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].map((g) => g.dataset.datum));
const aoDatumsBefore = await aoDatums(anna);
const aoClick = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
};

// The wall, along x at y = 6 m, and the grids: one along it at y = 7 m, one across at x = 15.5 m.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
await aoClick(anna, 12600, 6000);
await aoClick(anna, 14400, 6000);
await anna.keyboard.press('Escape');
const aoWall = await anna.waitForFunction(
  (known) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id) && p.shape)?.el.id ?? null,
  aoKnown,
).then((handle) => handle.jsonValue());
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:grid"]');
await anna.waitForFunction(() => S.tool === 'grid');
// A new grid of this page's, found by where it runs once it is drawn: its id, or null.
const aoGridAt = (page, [x0, y0, x1, y1]) =>
  page.evaluate(
    ([before, want]) =>
      [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].find(
        (g) => !before.includes(g.dataset.datum) && ['x0', 'y0', 'x1', 'y1'].every((k, i) => Math.abs(Number(g.dataset[k]) - want[i]) < 1),
      )?.dataset.datum ?? null,
    [aoDatumsBefore, [x0, y0, x1, y1]],
  );
const aoGrid = async (line) => {
  await aoClick(anna, line[0], line[1]);
  await aoClick(anna, line[2], line[3]);
  for (let tries = 0; tries < 150; tries += 1) {
    const id = await aoGridAt(anna, line);
    if (id) return id;
    await anna.waitForTimeout(200);
  }
  const said = await anna.evaluate((before) => ({
    tool: S.tool,
    pend: S.pend,
    toast: document.getElementById('toast-m')?.textContent,
    hint: document.getElementById('hint')?.textContent,
    datums: [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].filter((g) => !before.includes(g.dataset.datum)).map((g) => ({ ...g.dataset })),
  }), aoDatumsBefore);
  console.log(`      Anna's page: ${JSON.stringify(said)}`);
  throw new Error(`FAILED: a grid along ${line.join(', ')}`);
};
const aoAlong = await aoGrid([12000, 7000, 15000, 7000]);
await aoGrid([15500, 5000, 15500, 8000]);
await anna.keyboard.press('Escape');
await anna.keyboard.press('Escape');
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${aoWall}"] .body`);
pass(`Anna draws a wall (${aoWall}) and two grid lines at the right of the plan`);

// The wall's drawn box on a page, in plan millimetres: its middle and its edges across y.
const aoAcross = async (page) => {
  const found = await box(page, aoWall);
  const top = await page.evaluate(([sx, sy]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse()).y;
  }, [found.x, found.y]);
  const bottom = await page.evaluate(([sx, sy]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse()).y;
  }, [found.x, found.y + found.height]);
  return { top, bottom, middle: (top + bottom) / 2 };
};
// Waits until both pages show the wall so: `ok` of its box across y.
const aoWallIs = async (ok, label) => {
  for (const page of [anna, ben]) {
    let got;
    for (let tries = 0; tries < 150; tries += 1) {
      got = await aoAcross(page);
      if (ok(got)) break;
      await page.waitForTimeout(200);
    }
    check(ok(got), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)})`);
  }
};
const aoStart = await aoAcross(anna);
const aoTool = async (page, tool) => {
  await page.locator('#ribbon [data-rb-tab="mod"]').click();
  await page.locator(`#ribbon [data-rb-body="mod"] [data-act="dtool"][data-a="architecture:${tool}"]`).click();
  await page.waitForSelector(`#pv-side [data-modify-tool="${tool}"]`);
};
const aoUndo = async () => {
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
};

// Align, preferring wall centres: the grid along the wall, then the wall.
await aoTool(anna, 'align');
await anna.selectOption('#pv-side [data-key="modify-prefer"]', 'centres');
await aoClick(anna, 14800, 7000);
await anna.waitForSelector('#pv-canvas [data-align-reference-line]');
await aoClick(anna, 13500, aoStart.middle);
await aoWallIs((got) => Math.abs(got.middle - 7000) < 15, "Anna aligns the wall's centre onto the grid line, and both browsers show it there");
await shot(anna, 'anna-wall-aligned');
await aoUndo();
await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < 15, 'her undo takes the align back');

// Preferring faces: the face nearer her click lands on the grid line.
await anna.selectOption('#pv-side [data-key="modify-prefer"]', 'faces');
await aoClick(anna, 14800, 7000);
await aoClick(anna, 13500, aoStart.bottom - 20);
await aoWallIs((got) => Math.abs(got.bottom - 7000) < 15, 'preferring faces, the face she clicks nearer lands on the grid line');
await aoUndo();
await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < 15, 'and her undo takes that back');

// A grid across the reference is turned away in words, and nothing is sent.
await aoClick(anna, 14800, 7000);
await aoClick(anna, 15500, 6500);
await anna.waitForFunction(() => /does not run the same way/.test(document.getElementById('toast-m')?.textContent ?? ''));
pass('a line across the reference is turned away in words');
await anna.keyboard.press('Escape');

// Offset, 500 mm, Copy on: a click on the wall's upper half makes a copy 500 mm up the plan.
await aoTool(anna, 'offset');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('500 mm');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
check(await anna.locator('#pv-side [data-key="modify-offsetCopy"]').isChecked(), 'Offset starts with Copy on');
const aoWalls = await anna.evaluate(() => [...window.spare.elements.keys()]);
await aoClick(anna, 13500, aoStart.top + 10);
const aoCopy = await ben
  .waitForFunction(
    (known) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id) && p.shape)?.el.id ?? null,
    aoWalls,
    { timeout: 30000 },
  )
  .then((handle) => handle.jsonValue());
const aoCopyBox = await boxOf(ben.locator(`g.element[data-id="${aoCopy}"] .body`), 'the offset copy');
const aoOld = await box(ben, aoWall);
const aoPer = (await onPlan(ben, 0, 1000)).y - (await onPlan(ben, 0, 0)).y;
check(Math.abs(aoOld.y - aoCopyBox.y - aoPer / 2) < 2, `the copy (${aoCopy}) is 500 mm from the wall, on the side she clicked, in Ben's browser`);
await shot(anna, 'anna-wall-offset-copy');

// Copy off: a click below the grid along the wall moves it 1 m down the plan.
await anna.locator('#pv-side [data-key="modify-offsetCopy"]').uncheck();
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('1 m');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
await aoClick(anna, 14800, 7200);
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => document.querySelector(`#pv-canvas g.datum[data-datum="${id}"]`)?.dataset.y0 === '8000', aoAlong, { timeout: 30000 });
}
pass('with Copy off, the grid line moves 1 m to the side she clicked, in both browsers');
await anna.keyboard.press('Escape');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through align and offset matches the server's`);
}
