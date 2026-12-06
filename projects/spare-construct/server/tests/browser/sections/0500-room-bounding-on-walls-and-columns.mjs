console.log('\n   Room bounding, on walls and columns');
// Covers: app/tools/architecture/room-bounding.js crates/construct-api/src/cloud/bounding.rs
//   app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs
//   app/tools/architecture/column.js crates/construct-columns/ crates/construct-api/src/cloud/columns.rs
//   crates/construct-regen/src/columns.rs crates/construct-regen/src/column_plan.rs
// On Level 2's plan, where nothing else of the test stands, Anna places a room in each half of the
// building (set up through the page's own edit path). Ben picks the partition between the halves
// and unticks its Room Bounding in the properties palette: the server finds one room where there
// were two, the second redundant, and both browsers tag it so; his undo makes them two again. Anna
// places a column in the west room: a column bounds no room by default, so the room's area stays;
// she ticks the column's Room Bounding and the server takes its section out of the room's area,
// which both browsers tag; her undo gives the area back. Nobody changes what the other touched in
// the last 30 s without the other letting go first.
{
const rbModel = '/api/projects/example-1/models/arch-model';
const rbAsAnna = (path) => anna.evaluate((url) => fetch(url).then((r) => r.json()), `${rbModel}/${path}`);
const rbUntil = async (read, ok, label) => {
  for (let tries = 0; tries < 80; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}`);
};
const rbBox = async (page, id) => {
  const drawn = page.locator(`g.element[data-id="${id}"] .body`);
  for (let tries = 0; tries < 20; tries += 1) {
    await drawn.first().waitFor({ state: 'visible' });
    const found = await drawn.first().boundingBox();
    if (found) return found;
  }
  throw new Error(`${id} never stayed drawn long enough to find its box`);
};
const rbClickOn = async (page, id) => {
  const at = await rbBox(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
};
const rbTag = (id, part) => `#pv-canvas g.room-tag[data-room-tag="${id}"] text.${part}`;
const rbTagIs = (page, id, part, text) =>
  page.waitForFunction(([selector, want]) => document.querySelector(selector)?.textContent === want, [rbTag(id, part), text]);
const rbRoom = (id) => rbAsAnna(`filled/${id}`);
// The two rooms are two reads, each its own request, and the server works each out from one
// snapshot of the model: a picture of both is judged only when the two were read at one point of
// the log (`head`). An edit landing between the two reads gives a picture the model never had: the
// west room as it was beside the east room as it is now. Both reads must say their head: two error
// replies carry none, and two missing heads are not one point of the log.
const rbBoth = () => Promise.all([rbRoom('RB-1'), rbRoom('RB-2')]);
const rbOneState = (views) => views.every((view) => Number.isInteger(view.head)) && views[0].head === views[1].head;
const rbArea = (view) => Number.parseFloat(view.room.area);
const rbTick = '#pv-side input[data-key="room-bounding"]';
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
  await page.keyboard.press('Escape');
}
await anna.evaluate(() => {
  window.spare.edit('room.place', { element: 'RB-1', name: 'West', number: 'B1', level: '2', at: ['3000', '4000'], height: '2700 mm' });
  window.spare.edit('room.place', { element: 'RB-2', name: 'East', number: 'B2', level: '2', at: ['9000', '4000'], height: '2700 mm' });
});
const rbTwo = await rbUntil(
  rbBoth,
  (views) => rbOneState(views) && views.every((view) => view.room?.state === 'enclosed'),
  'the server finds both rooms enclosed',
);
const [rbWest, rbEast] = rbTwo.map((view) => view.room.area);
for (const page of [anna, ben]) {
  await rbTagIs(page, 'RB-1', 'room-area', rbWest);
  await rbTagIs(page, 'RB-2', 'room-area', rbEast);
}
pass(`a room in each half of Level 2, tagged in both browsers: ${rbWest} and ${rbEast}`);

// Ben picks the partition: its palette says it bounds rooms, by its category's default.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await rbClickOn(ben, 'W-205');
await ben.waitForSelector(rbTick);
check(await ben.locator(rbTick).isChecked(), "Ben picks the partition: its palette shows Room Bounding ticked");
check(
  /Default for its category/.test(await ben.locator('#pv-side').textContent()),
  'and says it comes from its category, as the wall tool declares it',
);
await ben.locator(rbTick).uncheck();
// One room: in one state of the model, the west room enclosed with an area of its own now (it was
// already enclosed before, with the area it had), and the east room redundant.
const rbOneRoom = (views) =>
  rbOneState(views) &&
  views[0].room?.state === 'enclosed' &&
  views[0].room.area !== rbWest &&
  views[1].room?.state === 'redundant';
const rbOne = await rbUntil(rbBoth, rbOneRoom, 'the server finds one room once the partition does not bound');
// A picture that meets every condition but the head: the two reads after the change, the east one
// given the head it had before it. It ends that wait only if the wait does not ask for one head.
const rbAcrossHeads = [rbOne[0], { ...rbOne[1], head: rbTwo[1].head }];
check(
  rbAcrossHeads[0].head !== rbAcrossHeads[1].head && !rbOneRoom(rbAcrossHeads),
  'a picture of two points of the log does not end that wait: the west and east rooms as they are after the change, the east one at the head it had before it',
);
check(
  rbArea(rbOne[0]) > rbArea(rbTwo[0]) + rbArea(rbTwo[1]),
  `Ben unticks the partition's Room Bounding: one room, ${rbOne[0].room.area}, more than the two were, and the other redundant`,
);
for (const page of [anna, ben]) {
  await rbTagIs(page, 'RB-1', 'room-area', rbOne[0].room.area);
  await rbTagIs(page, 'RB-2', 'room-state', 'Redundant');
}
pass('both browsers tag the one room with its new area and the other as redundant');
// His tick is unticked at once; the words are the server's, once it has read the wall again.
await ben.waitForFunction(() => /Set on this element/.test(document.querySelector('#pv-side')?.textContent ?? ''));
check(!(await ben.locator(rbTick).isChecked()), "Ben's palette says the partition's Room Bounding is set on it, unticked");
await shot(ben, 'ben-room-bounding-wall');

// His undo makes the partition bound again, and the rooms two.
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.bounding');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) {
  await rbTagIs(page, 'RB-1', 'room-area', rbWest);
  await rbTagIs(page, 'RB-2', 'room-area', rbEast);
}
pass("Ben's undo: the partition bounds rooms again, and both browsers tag the two rooms as they were");
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Anna places a column in the west room: it bounds no room by default.
const rbTypes = await rbAsAnna('columns');
if (!rbTypes.types.some((t) => t.id === 'column-concrete-400x400')) {
  await anna.evaluate(() => window.spare.edit('column.defaults', {}));
  await rbUntil(() => rbAsAnna('columns'), (view) => view.types.some((t) => t.id === 'column-concrete-400x400'), 'the default column types are made');
}
await anna.evaluate(() =>
  window.spare.edit('column.place', { element: 'RB-col', type: 'column-concrete-400x400', level: '2', at: ['3000', '2000'], height: '2700 mm' }),
);
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.elements.get('RB-col')?.shape);
await anna.waitForFunction(() => window.spare.pending.length === 0);
check((await rbRoom('RB-1')).room.area === rbWest, `a column placed in the west room bounds no room by default: the area stays ${rbWest}`);

// She picks it and ticks its Room Bounding: its 400 by 400 section is taken out of the room.
await anna.keyboard.press('Escape');
await rbClickOn(anna, 'RB-col');
await anna.waitForSelector(`${rbTick}:not(:checked)`);
check(/Default for its category/.test(await anna.locator('#pv-side').textContent()), "Anna picks the column: Room Bounding unticked, its category's default");
await anna.locator(rbTick).check();
const rbHoled = await rbUntil(
  () => rbRoom('RB-1'),
  (view) => view.room?.state === 'enclosed' && view.room.area !== rbWest,
  'the server takes the column out of the room',
);
check(
  Math.abs(Number.parseFloat(rbWest) - rbArea(rbHoled) - 0.16) < 0.011,
  `Anna ticks the column's Room Bounding: the room is ${rbHoled.room.area}, its 0.16 m² section taken out of ${rbWest}`,
);
for (const page of [anna, ben]) await rbTagIs(page, 'RB-1', 'room-area', rbHoled.room.area);
pass('both browsers tag the room with the area less the column');
await shot(anna, 'anna-room-bounding-column');

// Her undo gives the area back.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.bounding');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await rbTagIs(page, 'RB-1', 'room-area', rbWest);
pass("Anna's undo: the column bounds no room again, and both browsers tag the room's whole area");
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the rooms' and the column's included, matches the server's`);
}
}

