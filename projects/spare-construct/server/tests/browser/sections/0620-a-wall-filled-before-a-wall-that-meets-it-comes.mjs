console.log('\n   A wall filled before a wall that meets it comes');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
//   app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// A layered wall is built from the server's filling of its recipe, which holds its joints with the
// walls it meets, and every entry that may change where walls meet has each wall a page holds filled
// again. A page asks for a new wall's record and filling after the entry that makes it, and holds it
// only once both have come: an entry applied meanwhile found it not yet held, so a wall that came to
// meet its end left it as it was filled before (the rooms across levels section, on the kernel
// engine: Anna's page kept RA-S as filled before RA-E met its end, and its body differed from the
// server's). Here the server answers Anna's page's first ask for the filling of Ben's new wall SF-A
// at once, and the answer is held while Ben draws SF-B to meet SF-A's end and her page applies that
// entry. When the held answer comes, her page must fill SF-A again and build it as the server does,
// with its joint at SF-B.
{
const sfShape = '/api/projects/example-1/models/arch-model/shape/SF-A?lod=0';
const sfWithin = (promise, ms, label) =>
  new Promise((done, failed) => {
    const timer = setTimeout(() => failed(new Error(`FAILED: ${label}`)), ms);
    promise.finally(() => clearTimeout(timer)).then(done, failed);
  });
let sfAsks = 0;
let sfHeldHead = null;
let sfSawAsk;
const sfAsked = new Promise((saw) => {
  sfSawAsk = saw;
});
let sfLetGo;
const sfHeld = new Promise((go) => {
  sfLetGo = go;
});
// The first ask is answered by the server at once, and the answer held; any later ask goes through.
const sfHold = async (route) => {
  sfAsks += 1;
  if (sfAsks > 1) return route.continue();
  const response = await route.fetch();
  sfHeldHead = (await response.json()).head;
  sfSawAsk();
  await sfHeld;
  return route.fulfill({ response });
};
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
}
await anna.route('**/filled/SF-A', sfHold);
const sfDraw = (element, start, end) =>
  ben.evaluate(
    ([id, from, to]) => window.spare.edit('wall.draw', { element: id, type: 'wall-concrete-200', level: '2', start: from, end: to, height: '2700 mm' }),
    [element, start, end],
  );
const sfSeqOnBen = (element) =>
  ben.waitForFunction((id) => window.spare.elements.get(id)?.seq, element).then((handle) => handle.jsonValue());
await sfDraw('SF-A', ['30000', '26000'], ['34000', '26000']);
const sfA = await sfSeqOnBen('SF-A');
await sfWithin(sfAsked, 30000, "Ben draws SF-A: Anna's page asks for its filling, and the server's answer is held");
pass(`Ben draws SF-A (entry ${sfA}): the server fills it for Anna's page at entry ${sfHeldHead}, and that answer is held`);
await sfDraw('SF-B', ['34000', '26000'], ['34000', '29000']);
const sfB = await sfSeqOnBen('SF-B');
await anna.waitForFunction((seq) => window.spare.head >= seq, sfB);
const sfWhile = await anna.evaluate(() => window.spare.elements.has('SF-A'));
check(
  sfHeldHead < sfB && !sfWhile,
  `Ben draws SF-B to meet SF-A's end (entry ${sfB}), and Anna's page applies it while SF-A's filling, from entry ${sfHeldHead}, is held (her page holds SF-A: ${sfWhile})`,
);
sfLetGo();
// Every entry applied, and SF-A built from a filling no ask is still out for.
await anna.waitForFunction(() => [...window.spare.applying.values()].every((seqs) => seqs.size === 0));
await anna.waitForFunction(() => {
  const piece = window.spare.elements.get('SF-A');
  return piece?.shape && !piece.stale && !piece.filling;
});
const sfFilled = await anna.evaluate(() => window.spare.elements.get('SF-A').fill?.head);
check(
  sfFilled >= sfB,
  `when the held answer comes, Anna's page fills SF-A again: it is built from the server's filling at entry ${sfFilled}, SF-B's entry ${sfB} or later (asks for its filling: ${sfAsks})`,
);
// The server's body of SF-A, once it has built it with its joint at SF-B, is the one her page built.
const sfBody = () => anna.evaluate(() => window.spare.elements.get('SF-A')?.shape?.body);
const sfServer = () => anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), sfShape);
let sfSame = null;
for (let tries = 0; tries < 80 && !sfSame?.same; tries += 1) {
  const [here, stored] = [await sfBody(), await sfServer()];
  const server = stored?.built?.result?.shape;
  sfSame = { same: Boolean(here) && here === server?.body, here, server: server?.body, serverBounds: server?.bounds };
  if (!sfSame.same) await anna.waitForTimeout(100);
}
const sfBounds = await anna.evaluate(() => window.spare.elements.get('SF-A')?.shape?.bounds);
check(
  sfSame.same,
  `Anna's page builds SF-A as the server does, its joint at SF-B included${sfSame.same ? '' : ` (here ${sfSame.here}, ${JSON.stringify(sfBounds)}; server ${sfSame.server}, ${JSON.stringify(sfSame.serverBounds)})`}`,
);
await anna.unroute('**/filled/SF-A', sfHold);

// A room is filled again by any entry that changes something other than rooms: the rooms tool's
// own choice, noted through the same notes. Ben places room SF-R between the two walls, open on
// two sides; Anna's page's first ask for its filling is answered at once and held while Ben draws
// two room separation lines, SF-L1 and SF-L2, to close it, and her page applies both entries. A
// separation line is no wall, no type and no level, so only the rooms tool asks for the room
// again. When the held answer, the open room, comes, her page must fill the room again and tag it
// with the server's area.
const sfRoomUrl = '/api/projects/example-1/models/arch-model/filled/SF-R';
const sfRoomTag = (part) => `#pv-canvas g.room-tag[data-room-tag="SF-R"] text.${part}`;
let sfRoomAsks = 0;
let sfRoomHeld = null;
let sfRoomSawAsk;
const sfRoomAsked = new Promise((saw) => {
  sfRoomSawAsk = saw;
});
let sfRoomLetGo;
const sfRoomHolding = new Promise((go) => {
  sfRoomLetGo = go;
});
const sfRoomHold = async (route) => {
  sfRoomAsks += 1;
  if (sfRoomAsks > 1) return route.continue();
  const response = await route.fetch();
  sfRoomHeld = await response.json();
  sfRoomSawAsk();
  await sfRoomHolding;
  return route.fulfill({ response });
};
await anna.route('**/filled/SF-R', sfRoomHold);
await ben.evaluate(() =>
  window.spare.edit('room.place', { element: 'SF-R', name: 'Held room', number: 'H1', level: '2', at: ['32000', '27500'], height: '2700 mm' }),
);
const sfR = await sfSeqOnBen('SF-R');
await sfWithin(sfRoomAsked, 30000, "Ben places room SF-R: Anna's page asks for its filling, and the server's answer is held");
check(
  sfRoomHeld?.room?.state === 'not enclosed',
  `Ben places room SF-R (entry ${sfR}) between SF-A and SF-B: the server fills it for Anna's page at entry ${sfRoomHeld?.head}, ${sfRoomHeld?.room?.state}, and that answer is held`,
);
await ben.evaluate(() => {
  window.spare.edit('roomline.draw', { element: 'SF-L1', from: ['34000 mm', '29000 mm'], to: ['30000 mm', '29000 mm'], level: '2' });
  window.spare.edit('roomline.draw', { element: 'SF-L2', from: ['30000 mm', '29000 mm'], to: ['30000 mm', '26000 mm'], level: '2' });
});
const sfD = await sfSeqOnBen('SF-L2');
await anna.waitForFunction((seq) => window.spare.head >= seq, sfD);
const sfRoomWhile = await anna.evaluate(() => window.spare.elements.has('SF-R'));
check(
  sfRoomHeld.head < sfD && !sfRoomWhile,
  `Ben draws separation lines SF-L1 and SF-L2 to close the room (entry ${sfD}), and Anna's page applies them while the room's filling, from entry ${sfRoomHeld.head}, is held (her page holds SF-R: ${sfRoomWhile})`,
);
sfRoomLetGo();
await anna.waitForFunction(() => [...window.spare.applying.values()].every((seqs) => seqs.size === 0));
await anna.waitForFunction(() => {
  const piece = window.spare.elements.get('SF-R');
  return piece?.fill && !piece.stale && !piece.filling;
});
const sfRoomFilled = await anna.evaluate(() => window.spare.elements.get('SF-R').fill?.head);
check(
  sfRoomFilled >= sfD,
  `when the held answer comes, Anna's page fills the room again: from the server's filling at entry ${sfRoomFilled}, SF-L2's entry ${sfD} or later (asks for its filling: ${sfRoomAsks})`,
);
const sfRoomClosed = await until(
  () => anna.evaluate((url) => fetch(url).then((r) => r.json()), sfRoomUrl),
  (view) => view.room?.state === 'enclosed',
  'the server finds room SF-R enclosed by the walls and the separation lines',
);
for (const page of [anna, ben]) {
  await page.waitForFunction(([selector, want]) => document.querySelector(selector)?.textContent === want, [sfRoomTag('room-area'), sfRoomClosed.room.area]);
}
pass(`both browsers tag room SF-R enclosed, with the server's ${sfRoomClosed.room.area}`);
await anna.unroute('**/filled/SF-R', sfRoomHold);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the walls', the lines' and the room's included, matches the server's`);
}
await ben.evaluate(() => {
  window.spare.edit('room.delete', { element: 'SF-R' });
  for (const line of ['SF-L2', 'SF-L1']) window.spare.edit('roomline.delete', { element: line });
  for (const wall of ['SF-B', 'SF-A']) window.spare.edit('element.delete', { element: wall });
});
const sfGone = () => ['SF-A', 'SF-B', 'SF-L1', 'SF-L2', 'SF-R'].every((id) => !window.spare.elements.has(id));
for (const page of [anna, ben]) await page.waitForFunction(sfGone);
pass('Ben deletes the room, the lines and the walls, and both pages let them go');
}

