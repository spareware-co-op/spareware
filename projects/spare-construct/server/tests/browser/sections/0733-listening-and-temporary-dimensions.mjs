console.log('\n   Listening and temporary dimensions');
// Covers: app/core/listening.js app/core/tempdims.js app/core/snaps.js app/core/registry.js
//   app/tools/architecture/wall.js app/core/plan.js app/tools/architecture/door.js
//   app/tools/modify/common.js app/tools/modify/move.js
// On the snap deck (the section before's level): Anna takes the wall tool and clicks a start in
// clear ground; as she moves the pointer east the plan draws the length from her start to the
// pointer as a dimension. She types 3500 and Enter: the wall is drawn 3500 mm long exactly, the
// way the pointer pointed. Two walls the server draws 3000 mm apart, parallel to the snap deck's
// first wall: a click on the lower selects it, and its temporary dimensions show its length and
// the 3000.0 to the wall above. A click on the 3000.0 and 2500 typed moves the wall 500 mm up,
// exactly, in both pages; her undo takes it back. With the setting at wall faces the same
// distance reads face to face, 2800.0.
// A length between two of the model's grid steps is refused, naming the nearest two; Tab goes from
// the length to the angle, and 2000, Tab, 90 draws a wall straight up the plan. In Move the same
// dimension runs from the base point: 1000, Tab, 0 moves a wall 1000 mm east, exactly. While the
// door tool is over a wall the door a click would place shows its distances to the wall's ends; on
// the door placed, 1500 typed puts its centre 1500 mm from the start. With the setting at the
// openings' edges it reads 1050.0; a click on a witness handle steps it to the door's edge, a drag
// puts it back on the centre; the mark by a distance keeps it as a dimension of the view.
const tdWall = (id, y) =>
  anna.evaluate(
    ([w, at, level]) => window.spare.edit('wall.draw', { element: w, type: 'wall-concrete-200', level, start: ['2000', String(at)], end: ['8000', String(at)], height: '2700 mm' }),
    [id, y, snLevel.level],
  );
const tdValue = (to) => anna.locator(`#pv-canvas g.tempdim[data-to="${to}"] .tempdim-value`);
const tdAt = (page, id) => page.evaluate((w) => window.spare.elements.get(w)?.el.placement.y, id);
const tdShows = (to, text) =>
  anna.waitForFunction(([w, t]) => document.querySelector(`#pv-canvas g.tempdim[data-to="${w}"] .tempdim-value`)?.textContent === t, [to, text]);

// The sections between leave another view open: both open the snap deck's plan again, where the
// snaps section left its zoom.
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => (typeof closeDlg === 'function' ? closeDlg() : null));
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Snap deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, snPlan);
}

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
const tdAngle = await anna.evaluate(() => {
  const g = document.querySelector('#pv-canvas g.listening');
  return { at: Number(g.dataset.angle), text: g.querySelector('.listening-angle')?.textContent ?? '' };
});
check((tdAngle.at < 3 || tdAngle.at > 357) && /^\d+\.\d\d°$/.test(tdAngle.text), `and its angle from the plan's right, east about 0 degrees (${tdAngle.text})`);
await anna.keyboard.type('3500.0001');
await anna.waitForSelector('input.listening-box');
check((await anna.locator('input.listening-box').inputValue()) === '3500.0001', 'the length typed goes into a box over the dimension');
await anna.keyboard.press('Enter');
await anna.waitForFunction(() => document.getElementById('toast-m')?.textContent.includes("between two of the model's grid steps"));
const tdRefusedCount = await anna.evaluate(() => window.spare.elements.size);
check(
  (await anna.locator('input.listening-box').count()) === 1 && tdRefusedCount === tdBefore.length,
  `a length between two grid steps is refused, naming the nearest two, and no wall is drawn ("${await anna.locator('#toast-m').textContent()}")`,
);
await anna.locator('input.listening-box').fill('3500');
await anna.locator('input.listening-box').press('Enter');
const tdTyped = await snNewWall(anna, tdBefore);
const [tdA, tdB] = await snEnds(anna, tdTyped);
const tdSteps = (mm) => Math.round(mm * 6400);
check(tdSteps(tdB[0]) - tdSteps(tdA[0]) === 3500 * 6400 && tdSteps(tdB[1]) === tdSteps(tdA[1]), `Enter draws the wall 3500 mm long exactly, east as the pointer pointed (${JSON.stringify([tdA, tdB])})`);
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');

// A typed angle: Tab goes from the length to the angle.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector(wallTypeField);
await anna.evaluate(() => document.activeElement?.blur());
const tdBeforeUp = await anna.evaluate(() => [...window.spare.elements.keys()]);
const [tdUpX, tdUpY] = await onScreen(anna, 12000, 19000);
await anna.mouse.move(tdUpX, tdUpY, { steps: 3 });
await anna.mouse.click(tdUpX, tdUpY);
const [tdOnX, tdOnY] = await onScreen(anna, 14000, 19000);
await anna.mouse.move(tdOnX, tdOnY, { steps: 5 });
await anna.waitForSelector('#pv-canvas g.listening');
await anna.keyboard.type('2000');
await anna.waitForSelector('input.listening-box');
await anna.keyboard.press('Tab');
check(await anna.evaluate(() => document.activeElement?.classList.contains('listening-angle-box') === true), 'Tab goes from the length to the angle');
await anna.keyboard.type('90');
await anna.keyboard.press('Enter');
const tdUp = await snNewWall(anna, tdBeforeUp);
const [tdUa, tdUb] = await snEnds(anna, tdUp);
check(
  tdSteps(tdUb[0]) === tdSteps(tdUa[0]) && tdSteps(tdUa[1]) - tdSteps(tdUb[1]) === 2000 * 6400,
  `2000, Tab, 90 and Enter draw the wall 2000 mm long exactly, straight up the plan (${JSON.stringify([tdUa, tdUb])})`,
);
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

// The listening dimension in Move: a length and an angle typed move the wall exactly.
const tdWallX = (page) =>
  page.evaluate(() => {
    const { el } = window.spare.elements.get('W-td1');
    return Math.round(el.placement.x * 6400) + Number(String(el.recipe.args.start[0]).split(':').pop());
  });
const tdWasX = await tdWallX(anna);
await clickModel(anna, 5000, 10000);
await anna.waitForFunction(() => S.sel === 'W-td1');
await anna.evaluate(() => document.querySelector('#ribbon [data-act="dtool"][data-a="architecture:move"]').click());
await anna.waitForFunction(() => S.tool === 'move');
const [tdBaseX, tdBaseY] = await onScreen(anna, 5000, 7000);
await anna.mouse.move(tdBaseX, tdBaseY, { steps: 3 });
await anna.mouse.click(tdBaseX, tdBaseY);
const [tdToX, tdToY] = await onScreen(anna, 6500, 7000);
await anna.mouse.move(tdToX, tdToY, { steps: 5 });
await anna.waitForSelector('#pv-canvas g.listening');
pass('Move draws the listening dimension from its base point');
await anna.keyboard.type('1000');
await anna.waitForSelector('input.listening-box');
await anna.keyboard.press('Tab');
await anna.keyboard.type('0');
await anna.keyboard.press('Enter');
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.get('W-td1')?.el.placement.y === 0);
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'modify.move');
for (const page of [anna, ben]) {
  const x = await tdWallX(page);
  check(x - tdWasX === 1000 * 6400, `1000, Tab, 0 and Enter move the wall 1000 mm east, exactly (${x - tdWasX} steps)`);
}
await anna.evaluate(() => ACT.stackundo());
await ben.waitForFunction((was) => {
  const { el } = window.spare.elements.get('W-td1');
  return Math.round(el.placement.x * 6400) + Number(String(el.recipe.args.start[0]).split(':').pop()) === was;
}, tdWasX);
pass('and her undo puts it back');
await anna.waitForFunction(() => S.tool === 'select');

// Doors: temporary dimensions while one is placed, and on the one placed.
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForFunction(() => S.tool === 'door');
await anna.evaluate(() => document.activeElement?.blur());
const tdBeforeDoor = await anna.evaluate(() => [...window.spare.elements.keys()]);
const [tdDoorX, tdDoorY] = await onScreen(anna, 5000, 13000);
await anna.mouse.move(tdDoorX, tdDoorY - 40);
await anna.mouse.move(tdDoorX, tdDoorY, { steps: 4 });
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas g.tempdim.placing[data-to="W-td2"]').length === 2);
const tdPlacing = await anna.evaluate(() => [...document.querySelectorAll('#pv-canvas g.tempdim.placing .tempdim-shown')].map((t) => Number(t.textContent)));
check(
  tdPlacing.length === 2 && Math.round((tdPlacing[0] + tdPlacing[1]) * 10) === 60000,
  `as the door tool is over a wall, the door a click would place shows its distances to the wall's two ends (${tdPlacing.join(' and ')})`,
);
await anna.mouse.click(tdDoorX, tdDoorY);
const tdDoor = await anna
  .waitForFunction((was) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && !was.includes(p.el.id))?.el.id, tdBeforeDoor)
  .then((found) => found.jsonValue());
for (const page of [anna, ben]) await page.waitForFunction((d) => window.spare.elements.has(d), tdDoor);
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
const tdPickDoor = async (x) => {
  await clickModel(anna, x, 13000);
  await anna.waitForFunction((d) => S.sel === d, tdDoor);
};
const tdDoorValue = (end) => anna.locator(`#pv-canvas g.tempdim[data-theirs="${end}"] .tempdim-value`);
const tdDoorShows = (end, words, mine) =>
  anna.waitForFunction(
    ([e, w, m]) => {
      const g = document.querySelector(`#pv-canvas g.tempdim[data-theirs="${e}"]`);
      return g?.querySelector('.tempdim-value')?.textContent === w && g.dataset.mine === m;
    },
    [end, words, mine],
  );
await tdPickDoor(5000);
const tdDoorEnds = await Promise.all(['start', 'end'].map((end) => tdDoorValue(end).textContent()));
check(Math.round((Number(tdDoorEnds[0]) + Number(tdDoorEnds[1])) * 10) === 60000, `the door placed shows its distances to the wall's two ends, centre line to end (${tdDoorEnds.join(' and ')})`);
await tdDoorValue('start').click();
await anna.waitForSelector('input.tempdim-box');
await anna.locator('input.tempdim-box').fill('1500');
await anna.locator('input.tempdim-box').press('Enter');
await tdDoorShows('start', '1500.0', 'centre');
await tdDoorShows('end', '4500.0', 'centre');
pass("1500 typed in its distance to the wall's start puts the door's centre 1500 mm from the start, 4500 mm from the end");
await anna.waitForFunction(() => window.spare.pending.length === 0);
const tdAlong = await anna.evaluate((d) => window.spare.elements.get(d)?.el.props?.['@host.along'], tdDoor);
await ben.waitForFunction(([d, a]) => window.spare.elements.get(d)?.el.props?.['@host.along'] === a, [tdDoor, tdAlong]);
pass(`and both pages hold it there (${tdAlong})`);

// The setting for doors, windows and openings: the edges of the opening.
const tdOpenings = async (value) => {
  await anna.evaluate(() => ACT.stacktempdims());
  await anna.waitForSelector('#dlg-b input[name="tempdim-openings"]');
  await anna.locator(`#dlg-b input[name="tempdim-openings"][value="${value}"]`).check();
  await anna.click('#dlg-f [data-act="stacktempdimsapply"]');
  await anna.waitForSelector('#dlg', { state: 'hidden' });
  await tdPickDoor(3500);
};
await tdOpenings('openings');
await tdDoorShows('start', '1050.0', 'edge.start');
pass("with the setting at the openings' edges, the distance reads from the door's edge, 1050.0");
await tdOpenings('centre');
await tdDoorShows('start', '1500.0', 'centre');

// The witness handles: a click steps the end to the next line of the door, a drag puts it on the nearest.
await anna.locator('#pv-canvas g.tempdim[data-theirs="start"] rect.tempdim-witness[data-end="mine"]').click();
await tdDoorShows('start', '1050.0', 'edge.start');
pass("a click on the door's witness handle steps it to the door's edge: 1050.0");
const tdHandle = await anna.locator('#pv-canvas g.tempdim[data-theirs="start"] rect.tempdim-witness[data-end="mine"]').boundingBox();
const [tdMidX, tdMidY] = await onScreen(anna, 3500, 13000);
await anna.mouse.move(tdHandle.x + tdHandle.width / 2, tdHandle.y + tdHandle.height / 2);
await anna.mouse.down();
await anna.mouse.move(tdMidX, tdMidY, { steps: 6 });
await anna.mouse.up();
await tdDoorShows('start', '1500.0', 'centre');
pass("a drag of the handle to the door's centre line measures from the centre again: 1500.0");

// The mark by a distance keeps it as a dimension of the view.
const tdDims = (page) => page.evaluate(() => window.spare.dimensions?.list?.length ?? 0);
const tdDimsWere = await tdDims(ben);
await anna.locator('#pv-canvas g.tempdim[data-theirs="start"] g.tempdim-keep').click();
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (d) => window.spare.dimensions?.list?.some((x) => JSON.stringify(x).includes(`"${d}"`) && JSON.stringify(x).includes('wall.end.start')),
    tdDoor,
  );
}
pass("the mark by the distance keeps it as a dimension of the view, bound to the wall's start and the door, in both pages");

// Her undos take back the dimension, the door's move and the door.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'dimension.create');
await anna.evaluate(() => ACT.stackundo());
await ben.waitForFunction((was) => (window.spare.dimensions?.list?.length ?? 0) === was, tdDimsWere);
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo && window.spare.steps.undo.cmd !== 'dimension.create');
await anna.evaluate(() => ACT.stackundo());
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'hosted.place');
await anna.evaluate(() => ACT.stackundo());
for (const page of [anna, ben]) await page.waitForFunction((d) => !window.spare.elements.has(d), tdDoor);
pass('her undos take back the kept dimension, the move and the door, in both pages');
await anna.keyboard.press('Escape');
