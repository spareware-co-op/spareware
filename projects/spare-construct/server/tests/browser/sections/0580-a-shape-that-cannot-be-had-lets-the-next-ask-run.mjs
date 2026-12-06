console.log('\n   A shape that cannot be had lets the next ask run');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/core/shapes.js crates/construct-shapes/
//   crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs
// A piece is asked for again by each entry, one ask out at a time; an entry applied while the ask
// is out has it ask once more when it comes back. If the ask fails (here the server's stored shape
// for the wall comes back with an error), the newer ask must still run: it was dropped, and the wall
// stayed stale, not compared, until some later entry asked again. The page is a viewer's, which
// cannot build and asks the server for stored shapes; it is held at its first ask for the wall's
// shape while Anna drags the partition, and let go with an error once every entry has reached it.
{
const rfViewer = await signIn('anna', '**/shapes/**');
check(await rfViewer.evaluate(() => window.spare.viewing), 'a page that cannot build shapes loads, and asks the server for the shapes it draws');
for (const page of [anna, rfViewer]) {
  await page.keyboard.press('Escape');
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
}
let rfAsks = 0;
let rfLetGo = () => {};
const rfHeld = new Promise((done) => {
  rfLetGo = done;
});
await rfViewer.route(/\/shape\/W-205\?/, async (route) => {
  rfAsks += 1;
  if (rfAsks > 1) {
    await route.continue();
    return;
  }
  await rfHeld;
  await route.fulfill({ status: 500, contentType: 'application/json', body: '{"error":"the shape cannot be had"}' });
});
const rfPending = () => anna.waitForFunction(() => window.spare.pending.length === 0);
const rfServerHead = () => anna.evaluate(() => fetch('/api/projects/example-1').then((r) => r.json()).then((project) => project.head));
const rfPiece = () =>
  rfViewer.evaluate(() => {
    const piece = window.spare.elements.get('W-205');
    return { filling: piece.filling, stale: piece.stale, asked: piece.asked };
  });
// Anna drags the partition east. The page's first ask for the wall's shape comes to the route, and
// is held there.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await drag(anna, 'W-205', 25, 0);
await anna.mouse.up();
await rfPending();
for (let tries = 0; tries < 900 && rfAsks === 0; tries += 1) await anna.waitForTimeout(100);
const rfAtHold = await rfPiece();
// Then she drags it back: the entries come while the first ask is held, and move the ask on.
await drag(anna, 'W-205', -25, 0);
await anna.mouse.up();
await rfPending();
const rfHead = await rfServerHead();
await rfViewer.waitForFunction((head) => window.spare.head >= head, rfHead);
const rfWhile = await rfPiece();
check(
  rfAsks === 1 && rfAtHold.filling && rfWhile.filling && rfWhile.stale && rfWhile.asked > rfAtHold.asked,
  `the page's first ask for the wall's shape is held, and entries since have moved its ask on (asks sent: ${rfAsks}; filling: ${rfWhile.filling}; asked: ${rfAtHold.asked}, then ${rfWhile.asked})`,
);
rfLetGo();
let rfAfter = null;
for (let tries = 0; tries < 600 && !(rfAfter && !rfAfter.filling); tries += 1) {
  rfAfter = await rfViewer.evaluate(() => {
    const piece = window.spare.elements.get('W-205');
    return { filling: piece.filling, stale: piece.stale };
  });
  if (rfAfter.filling) await rfViewer.waitForTimeout(100);
}
check(
  rfAsks > 1 && !rfAfter.stale,
  `the first ask fails with an error, and the newer ask runs: the wall's shape is asked for again and the wall is no longer stale (asks sent: ${rfAsks}; stale: ${rfAfter.stale})`,
);
await rfViewer.context().close();
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => !window.spare.claims.has('W-205'));
}

