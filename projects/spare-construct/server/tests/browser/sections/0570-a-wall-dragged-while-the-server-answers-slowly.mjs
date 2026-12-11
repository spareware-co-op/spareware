console.log('\n   A wall dragged while the server answers slowly');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
//   app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs
// Each entry has every element that reads records filled again by the server (a wall dragged is one
// entry, when it is let go; a drag of other elements is an entry for each move). On a busy computer each filling comes late; a page that asked for every
// element again on every move queued all of them, and the room's last filling, the one the page
// keeps, came after the 30 s wait (issue #1404, Ben's page after his drag in the rooms section).
// Here Ben's page is answered as by a server that fills one element at a time, 500 ms each, while
// he drags Level 2's partition east: the west room grows, and his page tags it with the server's
// new area within the usual wait. Anna's page is answered as usual.
{
const slModel = '/api/projects/example-1/models/arch-model';
const slAsAnna = (path) => anna.evaluate((url) => fetch(url).then((r) => r.json()), `${slModel}/${path}`);
const slTag = (id, part) => `#pv-canvas g.room-tag[data-room-tag="${id}"] text.${part}`;
const slTagIs = (page, id, part, text) =>
  page.waitForFunction(([selector, want]) => document.querySelector(selector)?.textContent === want, [slTag(id, part), text]);
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
}
const slBefore = (await slAsAnna('filled/RB-1')).room.area;
for (const page of [anna, ben]) await slTagIs(page, 'RB-1', 'room-area', slBefore);
// One filling at a time for Ben's page: each ask waits its turn, 500 ms after the one before.
let slTurn = Promise.resolve();
let slAsked = 0;
const slOneAtATime = (route) => {
  slAsked += 1;
  slTurn = slTurn
    .then(() => new Promise((done) => setTimeout(done, 500)))
    .then(() => route.continue())
    .catch(() => {});
};
await ben.route('**/filled/**', slOneAtATime);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await drag(ben, 'W-205', 25, 0);
await ben.mouse.up();
await ben.waitForFunction(() => window.spare.pending.length === 0);
let slAfter = null;
for (let tries = 0; tries < 80 && !slAfter; tries += 1) {
  const view = await slAsAnna('filled/RB-1');
  if (view.room?.area && view.room.area !== slBefore) slAfter = view.room.area;
  else await anna.waitForTimeout(100);
}
check(
  slAfter !== null && Number.parseFloat(slAfter) > Number.parseFloat(slBefore),
  `Ben drags the partition east: the server gives the west room ${slAfter}, more than ${slBefore}`,
);
const slShown = await slTagIs(ben, 'RB-1', 'room-area', slAfter).then(
  () => true,
  () => false,
);
check(
  slShown,
  `with his page's fillings answered one at a time, 500 ms each, Ben's page tags the west room with the server's ${slAfter} (it asked for ${slAsked} fillings)`,
);
await ben.unroute('**/filled/**', slOneAtATime);
await slTagIs(anna, 'RB-1', 'room-area', slAfter);
pass("and Anna's page tags it so too");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction(() => !window.spare.claims.has('W-205'));
}

