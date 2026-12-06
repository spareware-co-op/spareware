console.log('\n   A level the page has left answers late');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/project/levels.js
//   crates/construct-levels/ crates/construct-api/src/cloud/levels.rs crates/construct-regen/src/levels.rs
//   app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs
// Issue #1436: door D-101 was not drawn on Ben's page, which had been to Level 2 and was back on Level 1.
// A page that goes to another level, or opens another model, asks the server for the pieces it now
// shows, and the answers can come in any order. An answer for a level or a model the page has left must
// change nothing; it once took out every piece it did not list, those the page was showing with them,
// and nothing asked for them again.
// Here Ben's page is on Level 1 of the architecture model and holds its pieces. First he goes to
// Level 2, whose answer is held on its way, and comes back to Level 1; then the held answer is let
// through, and every piece must still be held and drawn. Then the same with a model: he goes to Level 2
// (the answer held again), opens the interiors model, which shows Level 2 too, and the held answer for
// the architecture model is let through; the interiors model's pieces must stay as they are.
// Each time the test waits for that very answer to arrive, then for the page to have nothing more of
// the model's to fetch, before it reads the page.
{
const leArea = (url) => url.pathname.endsWith('/models/arch-model/area') && url.searchParams.get('level') === '2';
const leIsArea = (model, level) => (res) => {
  const url = new URL(res.url());
  return url.pathname.endsWith(`/models/${model}/area`) && url.searchParams.get('level') === level;
};
const leDrawnIds = () => [...document.querySelectorAll('#pv-canvas g.element[data-id] .body')].map((body) => body.closest('g.element').dataset.id).sort();
const leHeldIds = () => [...window.spare.elements.keys()].sort();
const leOpen = new Set();
const leFetches = /\/(area|record\/[^/]+|filled\/[^/]+|shape\/[^/]+)(\?|$)/;
const leStarted = (request) => {
  if (leFetches.test(request.url())) leOpen.add(request);
};
const leEnded = (request) => leOpen.delete(request);
// The page has nothing more of the model's to fetch, and has applied what it has: seen three times in a row.
const leSettled = async () => {
  let quiet = 0;
  for (let tries = 0; tries < 400 && quiet < 3; tries += 1) {
    await ben.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 20))));
    quiet = leOpen.size === 0 ? quiet + 1 : 0;
  }
  if (quiet < 3) throw new Error('FAILED: the page never stopped fetching pieces');
  await ben.waitForFunction(() => window.spare.pending.length === 0 && [...window.spare.applying.values()].every((seqs) => seqs.size === 0));
};
const leAtLevel = async (level) => {
  await ben.click(`#browser [data-act="view"][data-a="l${level}"]`);
  await ben.waitForFunction((want) => window.spare.level === want && window.spare.elements.size > 0 && document.querySelector('#pv-canvas g.element .body'), level);
  await leSettled();
};
// What the page holds and draws, and then, once the held answer has come and the page is still, again.
const leSame = async (before, words) => {
  const held = await ben.evaluate(leHeldIds);
  const drawn = await ben.evaluate(leDrawnIds);
  const lost = (want, got) => want.filter((id) => !got.includes(id));
  if (JSON.stringify(held) !== JSON.stringify(before.held) || lost(before.drawn, drawn).length) {
    console.log(`      gone: ${lost(before.held, held)}; no longer drawn: ${lost(before.drawn, drawn)}; arrived: ${lost(held, before.held)}`);
  }
  check(JSON.stringify(held) === JSON.stringify(before.held) && lost(before.drawn, drawn).length === 0, words(before));
};

ben.on('request', leStarted);
ben.on('requestfinished', leEnded);
ben.on('requestfailed', leEnded);
let leRoute = null;
let leFirst = true;
let leLetThrough = null;
let leHeld = null;
// The first ask for the architecture model's Level 2 is held on its way; any other goes through.
const leHold = async () => {
  leFirst = true;
  leHeld = new Promise((held) => {
    leLetThrough = held;
  });
  await ben.route(leArea, (route) => {
    if (!leFirst) return route.continue();
    leFirst = false;
    return leLetThrough(route);
  });
};
// Lets the held ask go, waits for its very answer to come to the page, then for the page to be still.
const leRelease = async () => {
  const route = leRoute;
  leRoute = null;
  const answer = ben.waitForResponse(leIsArea('arch-model', '2'));
  await route.continue();
  await answer;
  await leSettled();
};
try {
  await ben.keyboard.press('Escape');
  await leAtLevel('2');
  await leAtLevel('1');

  // A level the page has left.
  await leHold();
  await ben.click('#browser [data-act="view"][data-a="l2"]');
  leRoute = await leHeld;
  leOpen.delete(leRoute.request()); // held on purpose: the page is not "still fetching" for it
  await ben.waitForFunction(() => window.spare.level === '2');
  const leLevelOne = ben.waitForResponse(leIsArea('arch-model', '1'));
  await ben.click('#browser [data-act="view"][data-a="l1"]');
  const leLevelOnePieces = Object.keys((await (await leLevelOne).json()).pieces);
  // Every piece the Level 1 answer lists is held and drawn before the held answer is let through.
  await ben.waitForFunction((ids) => window.spare.level === '1' && ids.every((id) => window.spare.elements.has(id)), leLevelOnePieces);
  await leSettled();
  const leAtOne = { held: await ben.evaluate(leHeldIds), drawn: await ben.evaluate(leDrawnIds) };
  pass(`Ben's page is back on Level 1 with ${leAtOne.drawn.length} pieces drawn, while the answer for Level 2 is still on its way`);
  await leRelease();
  await leSame(leAtOne, (before) => `the answer for Level 2, coming after Ben's page is back on Level 1, takes none of its ${before.held.length} pieces away, and the ${before.drawn.length} drawn are still drawn`);
  await ben.unroute(leArea);

  // A model the page has left, at a level the page shows still.
  await leHold();
  await ben.click('#browser [data-act="view"][data-a="l2"]');
  leRoute = await leHeld;
  leOpen.delete(leRoute.request()); // held on purpose: the page is not "still fetching" for it
  const leInteriors = ben.waitForResponse(leIsArea('interiors-model', '2'));
  await ben.click('#browser [data-act="stackmodel"][data-a="interiors-model"]');
  const leInteriorsPieces = Object.keys((await (await leInteriors).json()).pieces);
  await ben.waitForFunction((ids) => window.spare.model?.id === 'interiors-model' && ids.length > 0 && ids.every((id) => window.spare.elements.has(id)), leInteriorsPieces);
  await leSettled();
  const leInInteriors = { held: await ben.evaluate(leHeldIds), drawn: await ben.evaluate(leDrawnIds) };
  pass(`Ben's page shows the interiors model's ${leInteriorsPieces.length} pieces on Level 2, while the architecture model's answer is still on its way`);
  await leRelease();
  await leSame(leInInteriors, (before) => `the answer of the architecture model, coming after Ben's page has opened the interiors model, takes none of its ${before.held.length} pieces away and adds none of its own`);
  await ben.unroute(leArea);
  // Ben's page is where it was.
  await ben.click('#browser [data-act="stackmodel"][data-a="arch-model"]');
  await ben.waitForFunction(() => window.spare.model?.id === 'arch-model');
  await leAtLevel('2');
} finally {
  // A held ask is never left held, whatever failed.
  if (leRoute) await leRoute.continue().catch(() => {});
  await ben.unroute(leArea).catch(() => {});
  ben.off('request', leStarted);
  ben.off('requestfinished', leEnded);
  ben.off('requestfailed', leEnded);
}
}

