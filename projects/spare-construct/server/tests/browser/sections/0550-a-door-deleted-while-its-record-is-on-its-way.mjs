console.log('\n   A door deleted while its record is on its way');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
// A page asks for an element's record by its hash after the entry that changes it, and builds it
// once it comes; the entries after that one can be applied first, a deletion of the same element
// among them. Here every record Anna's page asks for is held while Ben gives door D-104 a sill
// height and then deletes the door: when the held record comes, her page keeps the door deleted
// (issue #1401: a curtain wall Anna deleted came back on a slow runner, when the record of Ben's
// redo, asked for before her delete, came after it).
{
const ldWithin = (promise, ms, label) =>
  new Promise((done, failed) => {
    const timer = setTimeout(() => failed(new Error(`FAILED: ${label}`)), ms);
    promise.finally(() => clearTimeout(timer)).then(done, failed);
  });
let ldHolding = true;
const ldHeld = [];
let ldSawAsk;
const ldAsked = new Promise((saw) => {
  ldSawAsk = saw;
});
const ldHold = async (route) => {
  if (!ldHolding) return route.continue();
  ldSawAsk();
  await new Promise((go) => ldHeld.push(go));
  return route.continue();
};
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="D-104"]');
}
await anna.route('**/record/**', ldHold);
await ben.evaluate(() => window.spare.edit('element.param', { element: 'D-104', parameter: 'P-sill', value: '250 mm' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
const ldParam = await ben.evaluate(() => window.spare.head);
await anna.waitForFunction((head) => window.spare.head >= head, ldParam);
await ldWithin(ldAsked, 30000, "Ben gives the door a sill height: Anna's page asks for its new record, and it is held");
await ben.evaluate(() => window.spare.edit('element.delete', { element: 'D-104' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
const ldDeleted = await ben.evaluate(() => window.spare.head);
await anna.waitForFunction((head) => window.spare.head >= head && !window.spare.elements.has('D-104'), ldDeleted);
await ben.waitForSelector('#pv-canvas g.element[data-id="D-104"]', { state: 'detached' });
pass(`Ben deletes the door: Anna's page applies the delete while the door's new record is still held (${ldHeld.length} held)`);
ldHolding = false;
for (const go of ldHeld.splice(0)) go();
// Every entry applied, the held record's load among them, and the page drawn after that.
await anna.waitForFunction(() => [...window.spare.applying.values()].every((seqs) => seqs.size === 0));
await anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
const ldAfter = await anna.evaluate(() => ({
  held: window.spare.elements.has('D-104'),
  drawn: Boolean(document.querySelector('#pv-canvas g.element[data-id="D-104"]')),
}));
check(!ldAfter.held && !ldAfter.drawn, `when the held record comes, Anna's page keeps the door deleted (holds it: ${ldAfter.held}, draws it: ${ldAfter.drawn})`);
await anna.unroute('**/record/**', ldHold);
}

