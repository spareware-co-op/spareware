console.log("\n3. Two browsers each see the other's edit in under 200 ms");
// Covers: app/core/channel.js app/core/plan.js server/src/ws.rs server/src/service.rs app/core/state.js
//   crates/construct-api/src/cloud/access.rs
const ben = await signIn('ben');
await ben.waitForSelector('g.element[data-id="D-101"]');
const start = await position(ben, 'D-101');
await drag(anna, 'D-101', 120, 40);
await ben.waitForSelector('g.element[data-id="D-101"] rect.claim.theirs');
pass("Anna's claim shows on Ben's screen while she works");
const tag = await ben.locator('g.element[data-id="D-101"] text.claimt').textContent();
check(tag === 'Anna editing', 'with her name on it');
await shot(ben, 'ben-sees-anna-claim');
const blocked = await box(ben, 'D-101');
await ben.mouse.click(blocked.x + blocked.width / 2, blocked.y + blocked.height / 2);
await ben.waitForFunction(() =>
  document.getElementById('toast-m').textContent.includes('Anna is working on this'),
);
pass('Ben clicking it is told Anna is working on it');
await anna.mouse.up();
await ben.waitForFunction(
  ([x]) => Number(document.querySelector('g.element[data-id="D-101"]').dataset.x) !== x,
  start,
);
await anna.waitForTimeout(300);
const [atAnna, atBen] = [await position(anna, 'D-101'), await position(ben, 'D-101')];
check(atAnna.join() === atBen.join(), `both browsers show the door at ${atAnna}`);

await drag(ben, 'D-103', -100, -30);
await ben.mouse.up();
await ben.waitForTimeout(300);
const seen = await position(anna, 'D-103');
check(seen.join() === (await position(ben, 'D-103')).join(), "Anna's browser follows Ben's drag");

const toBen = await ben.evaluate(() => window.spare.latencies);
const toAnna = await anna.evaluate(() => window.spare.latencies);
console.log(`      Anna to Ben: ${stats(toBen)}`);
console.log(`      Ben to Anna: ${stats(toAnna)}`);
// Where the slowest edits spent their time, so a miss says which part to look at.
// Each also says what its page was doing from the orderer's stamp until its handler ran.
const withBusy = () =>
  window.spare.journeys.map((j) => ({ ...j, busy: window.spare.busyIn(j.orderer_ms, j.arrived_ms) }));
const journeys = [...(await ben.evaluate(withBusy)), ...(await anna.evaluate(withBusy))];
const took = (j) => j.to_server + j.to_page + j.to_screen;
for (const journey of journeys.sort((a, b) => took(b) - took(a)).slice(0, 3)) {
  const { busy, orderer_ms, sent_ms, got_ms, arrived_ms, ...times } = journey;
  console.log(`      slowest: ${took(journey)} ms, ${JSON.stringify(times)}`);
  // Where the time went: the server's write, the wire, the handler, and what the page was doing.
  console.log(`        server wrote it ${sent_ms - orderer_ms} ms after ordering, page handler began ${got_ms - sent_ms} ms later`);
  const rel = (at) => at - orderer_ms;
  for (const t of busy.longTasks) console.log(`        long task from +${rel(t.at)} ms for ${t.ms} ms`);
  for (const f of busy.frames) console.log(`        frame from +${rel(f.at)} ms for ${f.ms} ms (drawing step began ${f.render} ms in, style and layout ${f.layout} ms in)`);
  for (const d of busy.doing) console.log(`        page was in ${d.what} from +${rel(d.at)} ms for ${d.ms} ms`);
  for (const a of busy.asking) console.log(`        page asked ${a.path} from +${rel(a.at)} ms for ${a.ms} ms`);
}
check(
  Math.max(...toBen, ...toAnna) < 200,
  'every edit was drawn in the other browser in under 200 ms',
);
// The server works the whole document out for each read of the warnings, so a page keeps one read
// on its way at a time: reads started at every pause in the edits piled up under load, each slower
// than the last, and the edits arriving beside them were held back (issue 1405). Checked after the
// 200 ms verdict, so a failure here never hides it. Each page made reads (a page that made none
// proves nothing), no two overlapped, and once its last read is over its list is the server's.
for (const [who, page] of [['Ben', ben], ['Anna', anna]]) {
  // Every read the page made, noted when it starts and when it ends, so one still on its way
  // counts too (the page's list of what it asked the server for holds only finished ones).
  const reads = await page.evaluate(() => window.spare.warnReads.map((r) => [r.at, r.end ?? Date.now()]));
  console.log(`      ${who}'s page read the warnings ${reads.length} times: ${reads.map(([at, end]) => end - at).join(' ')} ms`);
  check(reads.length > 0, `${who}'s page read the warnings`);
  const overlap = reads.some(([at], k) => k > 0 && at < reads[k - 1][1]);
  check(!overlap, `${who}'s page never had two reads of the warnings on their way at once`);
  await page.waitForFunction(() => window.spare.warningsSettled());
  const agree = await page.evaluate(async () => {
    const c = window.spare;
    const server = await fetch(`/api/projects/${c.project}/models/${c.model.id}/warnings`).then((r) => r.json());
    const ids = (list) => JSON.stringify((list ?? []).map((w) => w.identity));
    return ids(server.warnings) === ids(c.warnings);
  });
  check(agree, `${who}'s list of the warnings is the server's once its reads are over`);
}

if (process.env.CPU_THROTTLE_LATE) {
  for (const session of slowable) {
    await session.send('Emulation.setCPUThrottlingRate', { rate: Number(process.env.CPU_THROTTLE_LATE) });
  }
}

if (process.env.STACK_KILL) {
  console.log('\n5. Killing and restarting the server mid-edit loses nothing');
  await drag(anna, 'D-102', 60, 40);
  execSync(process.env.STACK_KILL);
  await anna.waitForSelector('#saved[data-state="down"]');
  pass('Anna sees the connection drop, mid-drag');
  const target = await box(anna, 'D-102');
  await anna.mouse.move(target.x + 40, target.y + 40);
  await anna.mouse.up();
  execSync(process.env.STACK_START);
  await anna.waitForSelector('#saved[data-state="live"]');
  await ben.waitForSelector('#saved[data-state="live"]');
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  pass("her page reconnects and sends what wasn't confirmed");
  await ben.waitForTimeout(500);
  const [a, b] = [await position(anna, 'D-102'), await position(ben, 'D-102')];
  check(a.join() === b.join(), `Ben's browser ends with the door where Anna left it, ${a}`);
  await anna.reload();
  // A fresh page may draw the door from a view that regeneration left behind the log, then catch
  // up: the wait names the position the door must have, and the check reads it.
  await anna.waitForFunction(
    ([x, y]) => {
      const g = document.querySelector('g.element[data-id="D-102"]');
      return g && Number(g.dataset.x) === x && Number(g.dataset.y) === y;
    },
    a,
  );
  check((await position(anna, 'D-102')).join() === a.join(), 'and a fresh load agrees');
  // Anna's claim on the door outlives her reload: a claim lasts 30 s after her last edit, and the
  // server turns back anyone else's change to the door until then. Ben changes this door's type
  // further down, so Anna lets go of it the way a person does: she picks it, then clicks off it.
  const held = await box(anna, 'D-102');
  await anna.mouse.click(held.x + held.width / 2, held.y + held.height / 2);
  await anna.waitForFunction(() => window.spare.claims.get('D-102')?.person === 'anna');
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await ben.waitForFunction(() => !window.spare.claims.has('D-102'));
  pass('Anna lets go of the door, and Ben sees it free');
}

