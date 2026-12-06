console.log('\n   Rooms across levels, a wall from the level below');
// Covers: app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs app/tools/project/levels.js
//   crates/construct-levels/ crates/construct-api/src/cloud/levels.rs crates/construct-regen/src/levels.rs
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/
//   app/pkg/ server/src/shapes.rs server/src/geometry.rs crates/construct-regen/src/regenerator.rs
//   crates/construct-regen/src/kernel.rs crates/construct-regen/src/kernel/
//   crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// On Level 2's plan, away from everything else of the test, Anna draws three walls on Level 2 and a
// fourth on Level 1 that rises 4500 mm, through the height Level 2's rooms are found at (3000 mm
// plus the default 1200 mm), and places a room inside (all through the page's own edit path). The
// server finds the room enclosed by the wall from Level 1, and both browsers tag its area. Ben opens
// the Levels dialog and finds Level 2's rooms 1600 mm up instead: the wall from Level 1 stops at
// 4500 mm, below 4600, so the room is open, and both browsers tag it so. His undo puts the default
// back and the room is enclosed again. Nobody changes what the other touched in the last 30 s.
{
const raModel = '/api/projects/example-1/models/arch-model';
const raAsAnna = (path) => anna.evaluate((url) => fetch(url).then((r) => r.json()), `${raModel}/${path}`);
const raUntil = async (read, ok, label) => {
  for (let tries = 0; tries < 80; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}`);
};
const raTag = (part) => `#pv-canvas g.room-tag[data-room-tag="RA-1"] text.${part}`;
const raTagIs = (page, part, text) =>
  page.waitForFunction(([selector, want]) => document.querySelector(selector)?.textContent === want, [raTag(part), text]);
const raRoom = () => raAsAnna('filled/RA-1');
const raLevel = async (id) => (await raAsAnna('levels')).find((level) => level.id === id);
const raField = '#stack-manage [data-key="level-computation:2"]';
const [raOne, raTwo] = [await raLevel('1'), await raLevel('2')];
check(
  raOne?.shown === '0 mm' && raTwo?.shown === '3000 mm' && raTwo.computation_height === '1200 mm' && !raTwo.computation_set,
  "Level 1 is at 0 and Level 2 at 3000 mm, whose rooms are found at the default height, 1200 mm up",
);
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
  await page.keyboard.press('Escape');
}
await anna.evaluate(() => {
  const wall = (element, level, start, end, height) =>
    window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start, end, height });
  wall('RA-S', '2', ['20000', '20000'], ['24000', '20000'], '2700 mm');
  wall('RA-E', '2', ['24000', '20000'], ['24000', '23000'], '2700 mm');
  wall('RA-N', '2', ['24000', '23000'], ['20000', '23000'], '2700 mm');
  // On Level 1 and 4500 mm high: up through Level 2's rooms' height, 4200 mm above zero.
  wall('RA-W', '1', ['20000', '23000'], ['20000', '20000'], '4500 mm');
  window.spare.edit('room.place', { element: 'RA-1', name: 'Stair hall', number: 'A1', level: '2', at: ['22000', '21500'], height: '2700 mm' });
});
const raClosed = await raUntil(raRoom, (view) => view.room?.state === 'enclosed', 'the server finds the room enclosed by the wall from Level 1');
check(
  (raClosed.recipe?.args?.loops?.[0] ?? []).some((corner) => corner.wall === 'RA-W'),
  "the room's loop runs along RA-W, which stands on Level 1",
);
const raArea = raClosed.room.area;
// The concrete type is lined 12.5 mm either side by the layered walls section: its walls are as
// thick as the server says it is now.
const raThick = Number.parseFloat((await raAsAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200').thickness);
const raWant = `${(((4000 - raThick) * (3000 - raThick)) / 1e6).toFixed(2)} m²`;
check(
  raArea === raWant,
  `the room is the inside of the four walls, ${raThick} mm thick on the 4000 by 3000 mm lines: ${raArea}${raArea === raWant ? '' : `, not ${raWant}: ${JSON.stringify(raClosed.recipe?.args?.loops)}`}`,
);
for (const page of [anna, ben]) await raTagIs(page, 'room-area', raArea);
pass(`a room on Level 2 closed by a wall from Level 1, tagged in both browsers: ${raArea}`);
await anna.waitForFunction(() => window.spare.pending.length === 0);

// Ben finds Level 2's rooms 1600 mm up, in the Levels dialog: 4600 mm, above RA-W's top.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stacklevels"]').click();
await ben.waitForSelector(raField);
check(
  (await ben.locator(raField).inputValue()) === '' &&
    (await ben.locator(raField).getAttribute('placeholder')) === 'Rooms at 1200 mm',
  "the Levels dialog leaves Level 2's room height empty, the default, and says it is 1200 mm",
);
await ben.locator(raField).fill('1600');
await ben.locator(raField).press('Tab');
const raOpen = await raUntil(raRoom, (view) => view.room?.state === 'not enclosed', 'the server finds the room open once Level 2 is found above RA-W');
check(raOpen.room.area === undefined || raOpen.room.area === null, `Ben sets Level 2's room height to 1600 mm: RA-W stops below it, and the room is ${raOpen.room.state}`);
for (const page of [anna, ben]) await raTagIs(page, 'room-state', 'Not enclosed');
pass('both browsers tag the room not enclosed');
await ben.waitForFunction((selector) => document.querySelector(selector)?.value === '1600 mm', raField);
check((await raLevel('2')).computation_set, "the dialog shows Level 2's own room height, 1600 mm, and the server holds it on the level");
await shot(ben, 'ben-rooms-across-levels');
await ben.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await ben.waitForSelector('#dlg', { state: 'hidden' });

// His undo finds Level 2's rooms at the default again: RA-W bounds the room.
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'level.computation_height');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await raTagIs(page, 'room-area', raArea);
pass("Ben's undo: Level 2's rooms are found 1200 mm up again, RA-W closes the room, and both browsers tag its area");
check(!(await raLevel('2')).computation_set, "and Level 2's record holds no room height of its own again");
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the room's and the walls' included, matches the server's`);
}
}

