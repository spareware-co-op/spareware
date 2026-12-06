console.log('\n   Columns of an odd size');
// Covers: app/tools/architecture/column.js crates/construct-columns/
//   crates/construct-api/src/cloud/columns.rs crates/construct-regen/src/columns.rs
//   crates/construct-regen/src/column_plan.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs app/tools/architecture/room.js crates/construct-rooms/
//   crates/construct-spatial/ crates/construct-api/src/cloud/rooms.rs
//   crates/construct-api/src/cloud/spaces.rs crates/construct-regen/src/rooms.rs
//   crates/construct-regen/src/room_plan.rs app/tools/project/schedules.js crates/construct-schedules/
//   crates/construct-api/src/cloud/schedules.rs
// Piece A109. On Level 2's plan, Anna makes a column type of an odd number of grid steps each way,
// 400.00015625 by 300.00046875 mm (2,560,001 by 1,920,003 steps), through the page's own edit path,
// and places one in the west room: the server builds it from its edges, each size exactly the
// type's, and both browsers draw it and build its body as the server does. Ben makes a schedule of
// columns from the project browser and it lists the odd column. Anna picks the column and ticks its
// Room Bounding: the server takes its section out of the room's area, which both browsers tag; her
// undo gives the area back, and her next undo takes the column away in both browsers. Nobody changes
// what the other touched in the last 30 s without the other letting go first.
{
const osModel = '/api/projects/example-1/models/arch-model';
const osAsAnna = (path) => anna.evaluate((url) => fetch(url).then((r) => r.json()), `${osModel}/${path}`);
const osAs = (page, path) => page.evaluate((url) => fetch(url).then((r) => r.json()), `${osModel}/${path}`);
const osUntil = async (read, ok, label) => {
  for (let tries = 0; tries < 80; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}`);
};
const osBox = async (page, id) => {
  const drawn = page.locator(`g.element[data-id="${id}"] .body`);
  for (let tries = 0; tries < 20; tries += 1) {
    await drawn.first().waitFor({ state: 'visible' });
    const found = await drawn.first().boundingBox();
    if (found) return found;
  }
  throw new Error(`${id} never stayed drawn long enough to find its box`);
};
const osClickOn = async (page, id) => {
  const at = await osBox(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
};
const osTagIs = (page, id, text) =>
  page.waitForFunction(
    ([selector, want]) => document.querySelector(selector)?.textContent === want,
    [`#pv-canvas g.room-tag[data-room-tag="${id}"] text.room-area`, text],
  );
const osRoom = () => osAsAnna('filled/RB-1');
const osArea = (view) => Number.parseFloat(view.room.area);
const osTick = '#pv-side input[data-key="room-bounding"]';
const osTable = '#stack-sched table[data-schedule-table]';
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
  await page.keyboard.press('Escape');
}
// The west room of the room bounding section (placed again if this run started here without it).
if (!(await osRoom()).room) {
  await anna.evaluate(() =>
    window.spare.edit('room.place', { element: 'RB-1', name: 'West', number: 'B1', level: '2', at: ['3000', '4000'], height: '2700 mm' }),
  );
}
const osWhole = (await osUntil(osRoom, (view) => view.room?.state === 'enclosed', 'the west room is enclosed')).room.area;

// Anna makes the type and places a column of it.
await anna.evaluate(() =>
  window.spare.edit('column.type.create', {
    type: 'column-odd',
    name: 'Concrete 400.00015625 x 300.00046875',
    material: 'concrete-regular',
    section: { kind: 'rect', width: '400.00015625 mm', depth: '300.00046875 mm' },
  }),
);
const osType = (await osUntil(() => osAsAnna('columns'), (view) => view.types.some((t) => t.id === 'column-odd'), 'the server makes the odd type')).types.find(
  (t) => t.id === 'column-odd',
);
check(
  osType.width === '400.00015625 mm' && osType.depth === '300.00046875 mm',
  'Anna makes a column type of 400.00015625 by 300.00046875 mm, an odd number of grid steps each way, and the server holds both sizes exactly',
);
await anna.evaluate(() =>
  window.spare.edit('column.place', { element: 'OS-col', type: 'column-odd', level: '2', at: ['2000', '6000'], height: '2700 mm' }),
);
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.elements.get('OS-col')?.shape);
await anna.waitForFunction(() => window.spare.pending.length === 0);
const osRow = await osUntil(
  async () => (await osAsAnna('columns')).columns.find((c) => c.id === 'OS-col'),
  (c) => c?.state === 'built',
  'the server builds the odd column',
);
check(osRow.type === 'column-odd' && osRow.height === '2700 mm', 'the server builds the column of the odd type, 2700 mm high');
// Its ring, as the server fills it for both browsers: 2,560,001 steps along x and 1,920,003 along y.
for (const page of [anna, ben]) {
  const ring = (await osAs(page, 'filled/OS-col')).recipe.args.ring;
  const span = (axis) => Math.max(...ring.map((p) => p[axis])) - Math.min(...ring.map((p) => p[axis]));
  check(ring.length === 4 && span(0) === 2560001 && span(1) === 1920003, "its section is 2,560,001 by 1,920,003 grid steps face to face, the type's sizes exactly");
  await page.waitForSelector('g.element[data-id="OS-col"] .body.column.column-cut');
}
pass("both browsers draw the odd column cut, and its section is exactly its type's");
await shot(ben, 'ben-odd-column');

// Ben makes a schedule of columns: it lists the odd column.
await ben.locator('#browser [data-key="new-schedule-name"]').fill('Odd columns');
await ben.locator('#browser [data-key="new-schedule-category"]').selectOption({ label: 'Columns' });
await ben.locator('#browser [data-act="stacknewschedule"]').click();
await ben.waitForSelector(`${osTable} tr[data-row="OS-col"]`);
check(
  (await ben.locator(`${osTable} tr[data-row="OS-col"]`).textContent()).includes('OS-col'),
  "Ben's schedule of columns has a row for the odd column, by its name",
);
pass("Ben's schedule of columns lists the odd column");
await ben.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await ben.waitForSelector('#dlg', { state: 'hidden' });
const osSchedule = (await osAsAnna('schedules')).find((s) => s.name === 'Odd columns');
await ben.locator(`#browser [data-act="stackscheddelete"][data-a="${osSchedule.id}"]`).click();
await anna.waitForFunction(() => ![...document.querySelectorAll('#browser [data-act="stackschedule"] span')].some((s) => s.textContent === 'Odd columns'));

// Anna picks the column and ticks its Room Bounding: its section is taken out of the room.
await anna.keyboard.press('Escape');
await osClickOn(anna, 'OS-col');
await anna.waitForSelector(`${osTick}:not(:checked)`);
await anna.locator(osTick).check();
const osHoled = await osUntil(osRoom, (view) => view.room?.state === 'enclosed' && view.room.area !== osWhole, 'the server takes the odd column out of the room');
check(
  Math.abs(Number.parseFloat(osWhole) - osArea(osHoled) - 0.12) < 0.011,
  `Anna ticks the odd column's Room Bounding: the room is ${osHoled.room.area}, its 0.12 m² section taken out of ${osWhole}`,
);
for (const page of [anna, ben]) await osTagIs(page, 'RB-1', osHoled.room.area);
pass('both browsers tag the room with the area less the odd column');

// Her undo gives the area back; her next takes the column away in both browsers.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.bounding');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await osTagIs(page, 'RB-1', osWhole);
pass("Anna's undo: the odd column bounds no room again, and both browsers tag the room's whole area");
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'column.place');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('OS-col'));
await osUntil(async () => (await osAsAnna('columns')).columns.some((c) => c.id === 'OS-col'), (found) => !found, 'the undo takes the odd column away');
pass("Anna's next undo takes the odd column away, in both browsers and on the server");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the odd column's included, matches the server's`);
}
}

