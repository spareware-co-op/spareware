console.log('\n   A grid deleted while the page opening the model loads it');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/architecture/grid.js
//   crates/construct-grids/ crates/construct-api/src/cloud/grids.rs crates/construct-regen/src/datum.rs
// Opening a model, a page lists its grids and asks for each one's record while entries go on being
// applied. Here Ben makes a grid, Anna's page opens the model again (a reload) with that grid's
// record held, and Ben deletes the grid before it comes: her page must not put the grid back. Her
// page does not hold the grid yet when the delete comes, so the delete is applied as any element's
// is (its kind is known only from its record), and the grid's load must see it all the same.
{
const lgWithin = (promise, ms, label) =>
  new Promise((done, failed) => {
    const timer = setTimeout(() => failed(new Error(`FAILED: ${label}`)), ms);
    promise.finally(() => clearTimeout(timer)).then(done, failed);
  });
const lgGrids = '/api/projects/example-1/models/arch-model/kind/grid';
await ben.evaluate(() =>
  window.spare.edit('grid.create', { grid: 'G-late', name: 'LR', x0: '-3000', y0: '-1000', x1: '-3000', y1: '9000' }),
);
await ben.waitForFunction(() => window.spare.pending.length === 0);
await anna.waitForFunction(() => window.spare.datums.get('arch-model')?.has('G-late'));
const lgListed = await until(
  () => ben.evaluate((url) => fetch(url).then((r) => r.json()), lgGrids),
  (seen) => Boolean(seen.pieces?.['G-late']),
  'the server lists the new grid',
);
const lgHash = lgListed.pieces['G-late'];
pass("Ben makes grid LR, and Anna's page holds it");
let lgLetGo;
const lgHeld = new Promise((go) => {
  lgLetGo = go;
});
let lgSawAsk;
const lgAsked = new Promise((saw) => {
  lgSawAsk = saw;
});
const lgHold = async (route) => {
  lgSawAsk();
  await lgHeld;
  return route.continue();
};
await anna.route(`**/record/${lgHash}`, lgHold);
await anna.reload();
await lgWithin(lgAsked, 60000, "Anna's page, opening the model again, asks for the grid's record, and it is held");
await ben.evaluate(() => window.spare.edit('grid.delete', { grid: 'G-late' }));
await ben.waitForFunction(() => window.spare.pending.length === 0 && !window.spare.datums.get('arch-model')?.has('G-late'));
const lgDeleted = await ben.evaluate(() => window.spare.head);
await anna.waitForFunction((head) => window.spare.head >= head, lgDeleted);
check(
  (await anna.evaluate(() => document.documentElement.dataset.stack)) !== 'ready',
  "Ben deletes the grid: Anna's page applies the delete while it is still opening the model",
);
lgLetGo();
await anna.waitForSelector('html[data-stack="ready"]');
await anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
const lgAfter = await anna.evaluate(() => ({
  held: Boolean(window.spare.datums.get('arch-model')?.has('G-late')),
  drawn: Boolean(document.querySelector('#pv-canvas g.datum[data-datum="G-late"]')),
}));
check(!lgAfter.held && !lgAfter.drawn, `when the held record comes, Anna's page keeps the grid deleted (holds it: ${lgAfter.held}, draws it: ${lgAfter.drawn})`);
await anna.unroute(`**/record/${lgHash}`, lgHold);
await anna.waitForSelector('#saved[data-state="live"]');
}

