console.log('\n   A pick let go of before its claim comes back');
// Covers: app/core/late.js app/core/channel.js app/core/state.js crates/construct-api/src/cloud/access.rs
// Picking an element claims it, and letting go of it sends a release. A person who clicks off
// before her page has heard back about the claim must let go of it all the same, or the element
// stays claimed by her and nobody else can change it until the claim runs out (issue #1413: the
// curtain wall section, on a busy computer). Here everything the server sends Anna's page is held
// while she picks a wall of Level 2 and clicks off; once it has come and her page has heard back
// about all she sent, neither page holds the wall claimed.
{
let plHolding = false;
const plHeld = [];
let plToPage = null;
await anna.routeWebSocket(/\/ws\//, (ws) => {
  const server = ws.connectToServer();
  plToPage = (message) => ws.send(message);
  // While held, kept in the order they came; then each as it comes.
  server.onMessage((message) => {
    if (plHolding) plHeld.push(message);
    else ws.send(message);
  });
  ws.onMessage((message) => server.send(message));
});
// A route takes the sockets of documents loaded after it is set: her page loads again, and its
// socket goes through the route.
await anna.reload();
await anna.waitForSelector('html[data-stack="ready"]');
await anna.waitForSelector('#saved[data-state="live"]');
check(plToPage !== null, "Anna's page loads again, and its socket goes through the test's route");
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
}
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.pending.length === 0);
const plWall = await box(anna, 'W-201');
plHolding = true;
await anna.mouse.click(plWall.x + plWall.width / 2, plWall.y + plWall.height / 2);
await anna.waitForSelector('#pv-side input[data-key="room-bounding"]');
await shot(anna, 'anna-pick-let-go');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const plBefore = await anna.evaluate(() => ({
  claimed: window.spare.claims.has('W-201'),
  asked: window.spare.pending.map((edit) => `${edit.cmd} ${edit.args?.element ?? ''}`.trim()),
  said: document.getElementById('toast-m')?.textContent ?? '',
}));
check(
  !plBefore.claimed && plBefore.asked.includes('element.claim W-201'),
  `Anna picks the wall and clicks off before her page has heard back about her claim (her page holds it claimed: ${plBefore.claimed}; waiting: ${plBefore.asked.join(', ') || 'nothing'}; it said: ${plBefore.said || 'nothing'})`,
);
// What was held comes, in its order, and then each message as it comes.
plHolding = false;
for (const message of plHeld.splice(0)) plToPage(message);
await anna.waitForFunction(() => window.spare.pending.length === 0);
// Every entry up to the server's head applied in both pages, her release's too if she sent one.
const plHead = await anna.evaluate(() => fetch('/api/projects/example-1').then((r) => r.json()).then((project) => project.head));
for (const page of [anna, ben]) await page.waitForFunction((head) => window.spare.head >= head, plHead);
const plHolders = await Promise.all([anna, ben].map((page) => page.evaluate(() => window.spare.claims.get('W-201')?.name ?? 'nobody')));
check(
  plHolders.every((who) => who === 'nobody'),
  `once both pages have heard back, neither holds the wall claimed: her page let go of the claim it had asked for (held by: ${plHolders.join(', ')})`,
);
// The same pick asked for again: she picks the wall, clicks off and picks it again, and the page
// hears back about the first claim and its release but not yet about the second. Clicking off now
// must send a release for the second claim: the answer to the first one is not an answer to it.
plHolding = true;
await anna.mouse.click(plWall.x + plWall.width / 2, plWall.y + plWall.height / 2);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.mouse.click(plWall.x + plWall.width / 2, plWall.y + plWall.height / 2);
await anna.waitForFunction(() => window.spare.pending.filter((edit) => edit.cmd === 'element.claim').length === 2);
// What the server sends back, in its order, up to its entry and its confirmation of the first release.
const plSaid = (text) => (typeof text === 'string' ? JSON.parse(text) : {});
const plReleased = (text) => {
  const message = plSaid(text);
  return message.t === 'entry' && message.entry.cmd === 'element.release' && message.entry.args.element === 'W-201';
};
const plConfirmed = () => {
  const at = plHeld.findIndex(plReleased);
  if (at < 0) return -1;
  const counter = plSaid(plHeld[at]).entry.counter;
  return plHeld.findIndex((text) => plSaid(text).t === 'ack' && plSaid(text).counter === counter);
};
const plDeadline = Date.now() + 60000;
while ((plHeld.findIndex(plReleased) < 0 || plConfirmed() < 0) && Date.now() < plDeadline) await anna.waitForTimeout(100);
check(plHeld.findIndex(plReleased) >= 0 && plConfirmed() >= 0, "the server answers her first claim and its release while her page is still holding what it sends");
const plUpTo = Math.max(plHeld.findIndex(plReleased), plConfirmed()) + 1;
for (const message of plHeld.splice(0, plUpTo)) plToPage(message);
await anna.waitForFunction(() => window.spare.pending.length === 1);
const plAgain = await anna.evaluate(() => ({
  claimed: window.spare.claims.has('W-201'),
  asked: window.spare.pending.map((edit) => `${edit.cmd} ${edit.args?.element ?? ''}`.trim()),
}));
check(
  !plAgain.claimed && plAgain.asked.join(', ') === 'element.claim W-201',
  `her page has heard back about the first claim and its release, and still waits for the second claim (it holds the wall claimed: ${plAgain.claimed}; waiting: ${plAgain.asked.join(', ') || 'nothing'})`,
);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const plLeft = await anna.evaluate(() => window.spare.pending.map((edit) => `${edit.cmd} ${edit.args?.element ?? ''}`.trim()));
check(
  plLeft.join(', ') === 'element.claim W-201, element.release W-201',
  `Anna clicks off with her second claim still waiting, and her page sends the release for it (waiting: ${plLeft.join(', ') || 'nothing'})`,
);
plHolding = false;
for (const message of plHeld.splice(0)) plToPage(message);
await anna.waitForFunction(() => window.spare.pending.length === 0);
const plHeadAgain = await anna.evaluate(() => fetch('/api/projects/example-1').then((r) => r.json()).then((project) => project.head));
for (const page of [anna, ben]) await page.waitForFunction((head) => window.spare.head >= head, plHeadAgain);
const plHoldersAgain = await Promise.all([anna, ben].map((page) => page.evaluate(() => window.spare.claims.get('W-201')?.name ?? 'nobody')));
check(
  plHoldersAgain.every((who) => who === 'nobody'),
  `once both pages have heard back, neither holds the wall claimed: the second claim was let go of too (held by: ${plHoldersAgain.join(', ')})`,
);
}

