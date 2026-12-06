console.log('\n   Listening and temporary dimensions');
// Covers: app/core/listening.js app/core/tempdims.js app/core/snaps.js app/core/registry.js
//   app/tools/architecture/wall.js app/core/plan.js
// On the snap deck (the section before's level): Anna takes the wall tool and clicks a start in
// clear ground; as she moves the pointer east the plan draws the length from her start to the
// pointer as a dimension. She types 3500 and Enter: the wall is drawn 3500 mm long exactly, the
// way the pointer pointed. Two walls the server draws 3000 mm apart, parallel to the snap deck's
// first wall: a click on the lower selects it, and its temporary dimensions show its length and
// the 3000.0 to the wall above. A click on the 3000.0 and 2500 typed moves the wall 500 mm up,
// exactly, in both pages; her undo takes it back. With the setting at wall faces the same
// distance reads face to face, 2800.0.
const tdWall = (id, y) =>
  anna.evaluate(
    ([w, at, level]) => window.spare.edit('wall.draw', { element: w, type: 'wall-concrete-200', level, start: ['2000', String(at)], end: ['8000', String(at)], height: '2700 mm' }),
    [id, y, snLevel.level],
  );
const tdValue = (to) => anna.locator(`#pv-canvas g.tempdim[data-to="${to}"] .tempdim-value`);
const tdAt = (page, id) => page.evaluate((w) => window.spare.elements.get(w)?.el.placement.y, id);
const tdShows = (to, text) =>
  anna.waitForFunction(([w, t]) => document.querySelector(`#pv-canvas g.tempdim[data-to="${w}"] .tempdim-value`)?.textContent === t, [to, text]);

// The listening dimension while a wall is drawn, and a typed length.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector(wallTypeField);
await anna.evaluate(() => document.activeElement?.blur());
const tdBefore = await anna.evaluate(() => [...window.spare.elements.keys()]);
const [tdStartX, tdStartY] = await onScreen(anna, 12000, 16000);
await anna.mouse.move(tdStartX, tdStartY, { steps: 3 });
await anna.mouse.click(tdStartX, tdStartY);
const [tdEastX, tdEastY] = await onScreen(anna, 14100, 16000);
await anna.mouse.move(tdEastX, tdEastY, { steps: 5 });
await anna.waitForSelector('#pv-canvas g.listening');
const tdShown = await anna.evaluate(() => Number(document.querySelector('#pv-canvas g.listening').dataset.length));
check(tdShown > 1500 && tdShown < 2600, `after the first click the plan shows the length to the pointer as a dimension (${tdShown} mm)`);
await anna.keyboard.type('3500');
await anna.waitForSelector('input.listening-box');
check((await anna.locator('input.listening-box').inputValue()) === '3500', 'the length typed goes into a box over the dimension');
await anna.keyboard.press('Enter');
const tdTyped = await snNewWall(anna, tdBefore);
const [tdA, tdB] = await snEnds(anna, tdTyped);
const tdSteps = (mm) => Math.round(mm * 6400);
check(tdSteps(tdB[0]) - tdSteps(tdA[0]) === 3500 * 6400 && tdSteps(tdB[1]) === tdSteps(tdA[1]), `Enter draws the wall 3500 mm long exactly, east as the pointer pointed (${JSON.stringify([tdA, tdB])})`);
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');

// Temporary dimensions on a selected wall.
await tdWall('W-td1', 10000);
await tdWall('W-td2', 13000);
for (const page of [anna, ben]) await page.waitForFunction(() => ['W-td1', 'W-td2'].every((w) => window.spare.elements.get(w)?.fill?.recipe?.args?.layers));
await anna.waitForFunction(() => window.spare.pending.length === 0);
await clickModel(anna, 5000, 10000);
await anna.waitForFunction(() => S.sel === 'W-td1');
await tdShows('W-td2', '3000.0');
const tdLength = await anna.locator('#pv-canvas g.tempdim[data-tempdim="length"] text').textContent();
check(tdLength === '6000.0', `the selected wall shows its length, and 3000.0 to the wall above, centre line to centre line (length ${tdLength})`);
await tdValue('W-td2').click();
await anna.waitForSelector('input.tempdim-box');
check((await anna.locator('input.tempdim-box').inputValue()) === '3000.0', 'a click on the distance opens it for typing');
await anna.locator('input.tempdim-box').fill('2500');
await anna.locator('input.tempdim-box').press('Enter');
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.elements.get('W-td1')?.el.placement.y === 500);
pass('2500 typed moves the wall 500 mm toward the wall above, exactly, in both pages');
await tdShows('W-td2', '2500.0');
pass('and the distance reads 2500.0');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.move');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(() => window.spare.elements.get('W-td1')?.el.placement.y === 0);
check((await tdAt(anna, 'W-td1')) === 0, 'her undo puts the wall back, in both pages');

// The setting: wall faces.
await anna.evaluate(() => ACT.stacktempdims());
await anna.waitForSelector('#dlg-b input[name="tempdim-walls"][value="centre"]:checked');
await anna.locator('#dlg-b input[name="tempdim-walls"][value="faces"]').check();
await anna.click('#dlg-f [data-act="stacktempdimsapply"]');
await anna.waitForSelector('#dlg', { state: 'hidden' });
await clickModel(anna, 5000, 10000);
await anna.waitForFunction(() => S.sel === 'W-td1');
await tdShows('W-td2', '2800.0');
pass('with the setting at wall faces, the distance reads face to face, 2800.0');
await anna.evaluate(() => ACT.stacktempdims());
await anna.locator('#dlg-b input[name="tempdim-walls"][value="centre"]').check();
await anna.click('#dlg-f [data-act="stacktempdimsapply"]');
await anna.waitForSelector('#dlg', { state: 'hidden' });
await shot(anna, 'anna-temporary-dimensions');
await anna.keyboard.press('Escape');
