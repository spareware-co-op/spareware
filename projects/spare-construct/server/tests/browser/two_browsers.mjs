// Two real browsers on the real page: separate sign-ins, real mouse drags. Needs the stack running
// on a fresh seed; scripts/run-browser-test.sh sets that up.
//   STACK_URL    the server, default http://localhost:8080
//   BROWSER      a browser channel, msedge or chrome, or bundled for Playwright's own; default msedge
//   STACK_KILL   a command that kills the server the hard way
//   STACK_START  a command that starts it again
//   SHOTS        a folder for screenshots
//   STACK_GEOMETRY  kernel when the server runs on the geometry kernel, as the page must then too
import { execSync } from 'node:child_process';
import { chromium } from 'playwright-core';

// One section on its own, or the state each section leaves saved: see sections.mjs. With neither
// SAVE_SECTIONS nor START_AT set, none of this runs and the test below runs whole, as always.
//   SAVE_SECTIONS=<folder>  after each section, save the state it leaves
//   START_AT=<label>        start at that section, on the state saved after the one before it
//   ONLY=1                  with START_AT: that section alone       START_AT=?  lists the sections
//   STOP_AT=<label>         with START_AT: run from it through that section
//
// Each section's heading is followed by a "// Covers:" comment: the paths of the program the section
// tests, from projects/spare-construct/ ('app/...', 'crates/...', 'server/src/...'; a path that ends
// in '/' is a folder; one that starts with '/' is from the repository's root), on one line or more
// (a line after the first starts with "//  "). A change to one of them runs the test in the workflow
// from that section to its end (select.mjs says how sections are chosen). A new section needs its own
// Covers line, and a Covers path must name something in the repository, or the workflow fails.
if (!globalThis.__sectionsChild && (process.env.SAVE_SECTIONS || process.env.START_AT)) {
  await (await import('./sections.mjs')).runSections(import.meta.url);
  process.exit(0);
}

const base = process.env.STACK_URL || 'http://localhost:8080';
const shots = process.env.SHOTS;
const channel = process.env.BROWSER || 'msedge';
const browser = await chromium.launch(channel === 'bundled' ? {} : { channel });

function pass(label) {
  console.log(`PASS  ${label}`);
}

function check(ok, label) {
  if (!ok) throw new Error(`FAILED: ${label}`);
  pass(label);
}

const slowable = [];

async function signIn(person, blocked) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  if (blocked) await context.route(blocked, (route) => route.abort());
  const page = await context.newPage();
  // CPU_THROTTLE=4 makes every page four times slower, to bring out what a slow runner shows.
  // CPU_THROTTLE_LATE=10 does the same only once the 200 ms section is over, to reach what comes after.
  if (process.env.CPU_THROTTLE || process.env.CPU_THROTTLE_LATE) {
    const session = await context.newCDPSession(page);
    slowable.push(session);
    if (process.env.CPU_THROTTLE) await session.send('Emulation.setCPUThrottlingRate', { rate: Number(process.env.CPU_THROTTLE) });
  }
  page.on('pageerror', (e) => {
    console.error(`${person}'s page: ${e}`);
    process.exit(1);
  });
  await page.goto(`${base}/auth/login?hint=${person}@example.test`);
  await page.waitForSelector('html[data-stack="ready"]');
  await page.waitForSelector('#saved[data-state="live"]');
  return page;
}

// A drawn thing's box on screen. A redraw (after Escape, a claim, an edit, an undo or a redo)
// replaces the drawing, and boundingBox() is null while it is away, so wait until it is drawn
// again (a slow runner caught a wall away once, between Escape and the click on it, and a grid's
// bubble away once, just after a redo). Never read boundingBox() of anything in the drawing
// directly: go through here.
async function boxOf(drawn, what) {
  for (let tries = 0; tries < 20; tries += 1) {
    await drawn.waitFor({ state: 'visible' });
    const found = await drawn.boundingBox();
    if (found) return found;
  }
  throw new Error(`${what} never stayed drawn long enough to find its box`);
}
const box = (page, id) => boxOf(page.locator(`g.element[data-id="${id}"] .body`), id);
const position = (page, id) =>
  page
    .locator(`g.element[data-id="${id}"]`)
    .evaluate((g) => [Number(g.dataset.x), Number(g.dataset.y)]);

async function drag(page, id, dx, dy, steps = 25) {
  const from = await box(page, id);
  const x = from.x + from.width / 2;
  const y = from.y + from.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= steps; i += 1) {
    await page.mouse.move(x + (dx * i) / steps, y + (dy * i) / steps);
    await page.waitForTimeout(16);
  }
}

async function shot(page, name) {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
}

function stats(list) {
  const sorted = [...list].sort((a, b) => a - b);
  const at = (share) => sorted[Math.floor((sorted.length - 1) * share)];
  return `${sorted.length} edits, median ${at(0.5)} ms, 95% ${at(0.95)} ms, worst ${sorted.at(-1)} ms`;
}

console.log('\n   Before signing in');
// Covers: app/connect.js app/core/hub.js app/core/open.js server/src/directory.rs server/src/recent.rs
//   /projects/kit/services/accounts/
const stranger = await (await browser.newContext()).newPage();
await stranger.goto(base);
await stranger.waitForSelector('#stack-signin a[href="/auth/login"]');
check(!(await stranger.locator('#app').isVisible()), 'the page offers sign-in and shows nothing else');
await shot(stranger, 'sign-in');

console.log('\n1. Anna logs in and lands in Company 1');
// Covers: app/connect.js app/core/hub.js app/core/open.js server/src/directory.rs server/src/recent.rs
//   /projects/kit/services/accounts/
const anna = await signIn('anna');
await anna.waitForSelector('g.element[data-id="D-101"]');
check((await anna.locator('#stack-hub').inputValue()) === 'company-1', 'the page opens in Company 1');
check((await anna.locator('#stack-project').textContent()) === 'Example model 1', 'on Example model 1');
check((await anna.locator('#ribbon [role="tab"]').count()) >= 5, "in the demo's own ribbon");
check(await anna.locator('#pal-browser').isVisible(), 'with its project browser palette');
check(await anna.locator('#pal-props').isVisible(), 'and its properties palette');
await shot(anna, 'anna-company-1');

console.log('\n2. Dan switches between Company 2 and Company 1');
// Covers: app/connect.js app/core/hub.js app/core/open.js server/src/directory.rs server/src/recent.rs
//   /projects/kit/services/accounts/
const dan = await signIn('dan');
check((await dan.locator('#stack-hub').inputValue()) === 'company-2', 'Dan starts in Company 2');
check((await dan.locator('#stack-project').textContent()).includes('(bridged)'), 'with his own project');
await dan.locator('#stack-hub').selectOption('company-1');
await dan.waitForSelector('[data-hidden-folder="arch"]');
check((await dan.locator('#stack-project').textContent()) === 'Example model 1', 'he switches to Company 1');
const wip = await dan.locator('[data-folder="arch/wip"]').count();
check(wip === 0, "the Architecture team's WIP isn't there for him");
check((await dan.locator('[data-model="arch-model"]').count()) === 0, 'nor is the Arch model');
check((await dan.locator('[data-package]').count()) > 0, 'Shared packages are');
await shot(dan, 'dan-company-1');
await dan.locator('#stack-hub').selectOption('company-2');
await dan.waitForSelector('[data-folder="structure/wip"]');
pass('and back to Company 2, where his WIP is');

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

console.log('\n4. Arch v12 is shared, bridged and consumed, on the page');
// Covers: app/core/browser.js crates/construct-versions/ server/src/service.rs
await anna.click('#browser [data-act="stackshare"][data-a="arch-model"]');
await anna.waitForSelector('[data-package="arch-package-v12"]');
pass('Anna clicks Share and Arch package v12 appears in Shared');
await anna.click('[data-act="stackbridge"][data-a="arch-package-v12"]');
await anna.waitForSelector('#dlg-b [data-act="stackpick"]');
const choices = anna.locator('#dlg-b li');
check(
  await choices.filter({ hasText: 'Company 3' }).locator('button').isDisabled(),
  "Company 3 can't be chosen: it hasn't permitted the bridge",
);
await shot(anna, 'anna-bridge');
await choices.filter({ hasText: 'Company 2' }).locator('button').click();
await anna.waitForFunction(() =>
  document.getElementById('toast-m').textContent.includes('Bridged to Company 2'),
);
pass('Anna bridges it to Company 2');
await dan.reload();
await dan.waitForSelector('[data-incoming] [data-act="stacktake"]');
await dan.click('[data-act="stacktake"]');
const consumed = '[data-package="company-1.arch-package-v12"]';
await dan.waitForSelector(consumed);
pass('Dan takes it into Consumed');
await dan.click(consumed);
await dan.waitForSelector('g.element[data-id="D-101"]');
pass('and opens it in the plan as a fixed version');
await shot(dan, 'dan-consumed');

console.log('\n   Drawing and deleting');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
const newWall = () =>
  [...document.querySelectorAll('g.element')].find((g) => /^W-[0-9a-f]{8}$/.test(g.dataset.id))
    ?.dataset.id;
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
const area = await anna.locator('#pv-canvas').boundingBox();
await anna.mouse.click(area.x + area.width * 0.3, area.y + area.height * 0.55);
await anna.mouse.click(area.x + area.width * 0.6, area.y + area.height * 0.55);
await ben.waitForFunction(newWall);
pass("Anna's new wall appears in Ben's browser");
const wallId = await ben.evaluate(newWall);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
const wallBox = await box(anna, wallId);
await anna.mouse.click(wallBox.x + wallBox.width / 2, wallBox.y + wallBox.height / 2);
await ben.waitForFunction(() =>
  [...document.querySelectorAll('g.element')].some((g) => /^D-[0-9a-f]{8}$/.test(g.dataset.id)),
);
pass('and so does a door placed on it');
const hosted = await ben.evaluate(() => {
  const door = [...window.spare.elements.values()].find((p) => /^D-[0-9a-f]{8}$/.test(p.el.id));
  return { id: door.el.id, face: door.el.references[0], along: door.el.props['@host.along'] };
});
check(
  hosted.face.element === wallId && hosted.face.kind === 'face' && /^length:q0:/.test(hosted.along),
  'hosted on a named face of that wall at an offset along it, not on the wall',
);
await anna.keyboard.press('Escape');
const wallBoxAgain = await box(anna, wallId);
await anna.mouse.click(wallBoxAgain.x + 20, wallBoxAgain.y + wallBoxAgain.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await anna.waitForFunction(() =>
  document.getElementById('toast-m').textContent.includes('still hosts 1 element'),
);
pass('a wall with a door on it is not deleted, and the server says why');
const doorBox = await box(anna, hosted.id);
await anna.mouse.click(doorBox.x + doorBox.width / 2, doorBox.y + doorBox.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction(
  (id) => !document.querySelector(`g.element[data-id="${id}"]`),
  hosted.id,
);
const wallBoxLast = await box(anna, wallId);
await anna.mouse.click(wallBoxLast.x + 20, wallBoxLast.y + wallBoxLast.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction(
  (id) => !document.querySelector(`g.element[data-id="${id}"]`),
  wallId,
);
pass("deleting the door and then the wall takes them off Ben's screen");

// The 3D view's scene store (app/core/view3d/store.js, piece A116): that it writes only what changed,
// that what it holds sits where the elements are, and that it grows, packs and takes its origin again
// without moving anything. One self-contained function, so it runs inside Anna's page against the
// page's own three.js and view3d.js (`storeChecks.toString()`); it draws nothing (the pixels are
// compared by app/view3d-check.html). Between the two markers so that a developer can lift it out and
// run it under Node against the repository's three.js: [{ ok, label }] = await storeChecks(THREE, elementMeshes).
// --- the 3D store's checks, begin ---
async function storeChecks(THREE, elementMeshes) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  const paint = (colour) => new THREE.MeshLambertMaterial({ color: colour });
  const paints = { wall: paint(0x888888), door: paint(0x2f6fb3), other: paint(0xc9c6bd) };
  const partPaints = { glass: paint(0x99ccff), timber: paint(0xaa7744) };
  const material = { glass: 'glass', timber: 'timber' }; // which paint a part's material has now: tests change it
  const partPaint = (name) => partPaints[material[name]] ?? null;

  // A box as the page's shapes come (plain lists, from JSON): corners in model mm, two triangles to a face.
  const corners = (x0, y0, z0, w, d, h) => {
    const out = [];
    for (const z of [z0, z0 + h]) for (const y of [y0, y0 + d]) for (const x of [x0, x0 + w]) out.push(x, y, z);
    return out;
  };
  // Every triangle wound outward as the model's shapes are (the volume they enclose is positive).
  const faces = [0, 3, 1, 0, 2, 3, 4, 7, 6, 4, 5, 7, 0, 5, 4, 0, 1, 5, 2, 7, 3, 2, 6, 7, 0, 6, 2, 0, 4, 6, 1, 7, 5, 1, 3, 7];
  const solid = (body, x0, y0, z0, w, d, h) => ({
    body,
    bounds: { min: [x0, y0, z0], max: [x0 + w, y0 + d, z0 + h] },
    displays: [{ mesh: { positions: corners(x0, y0, z0, w, d, h), indices: [...faces] }, parts: [] }],
  });
  // Boxes side by side drawn as parts, each of its own material (`names`), each 500 mm wide; `lift`
  // raises the first one's outline, so the same body can be drawn in parts that lie differently.
  const layered = (body, names, lift = 0) => {
    const positions = [];
    const indices = [];
    names.forEach((_, n) => {
      positions.push(...corners(n * 500, 0, 0, 500, 100, 2000));
      indices.push(...Array.from(faces, (i) => i + n * 8));
    });
    return {
      body,
      bounds: { min: [0, 0, 0], max: [names.length * 500, 100, 2000] },
      displays: [{
        mesh: { positions, indices },
        parts: names.map((material, n) => ({
          material, outline: [[n * 500, n === 0 ? lift : 0], [n * 500 + 500, 0]], triangles: [n * 12, 12],
        })),
      }],
    };
  };
  const twoParts = (body, names) => layered(body, names);
  const piece = (id, kind, at, shape) => ({ el: { id, kind, placement: { x: at[0], y: at[1], z: at[2] } }, shape });

  // Where element `id` is, as the store holds it: its slots' first corners in three.js's axes,
  // with the group's offset and the slot's matrix put back.
  const matrix = new THREE.Matrix4();
  const held = (view, id, part = 0) => {
    const slot = view.store.slots(id)[part];
    slot.mesh.getMatrixAt(slot.instance, matrix);
    const range = slot.mesh.getGeometryRangeAt(slot.geometry);
    const at = slot.mesh.geometry.getAttribute('position');
    const g = view.group.position;
    return [
      at.getX(range.vertexStart) + matrix.elements[12] + g.x,
      at.getY(range.vertexStart) + matrix.elements[13] + g.y,
      at.getZ(range.vertexStart) + matrix.elements[14] + g.z,
    ];
  };
  // Where the same corner should be: the shape's own corner and the piece's placement, model z up.
  const wanted = (p, part = null) => {
    const { mesh, parts } = p.shape.displays[0];
    const first = part === null || !parts.length ? mesh.indices[0] : mesh.indices[parts[part].triangles[0] * 3];
    const [x, y, z] = [mesh.positions[first * 3], mesh.positions[first * 3 + 1], mesh.positions[first * 3 + 2]];
    return [p.el.placement.x + x, p.el.placement.z + z, p.el.placement.y + y];
  };
  const near = (a, b) => a.every((v, k) => Math.abs(v - b[k]) < 0.05);
  // Every slot of every element (parts painted alike are one slot) has its first corner where the first
  // of its parts' first corner should be.
  const allWhereTheyAre = (view, pieces) =>
    pieces.every((p) => {
      const slots = view.store.slots(p.el.id);
      const drawnInParts = p.shape.displays[0].parts.length > 0;
      return slots.length > 0 && slots.every((slot, n) => near(held(view, p.el.id, n), wanted(p, drawnInParts ? slot.parts[0] : null)));
    });
  const wrote = (view) => view.store.inspect().last;
  // What the card holds for one slot: its corners and indices (as the batch holds them), and the signed
  // volume its triangles enclose in three.js's axes. The model's shapes are wound outward (a positive
  // volume in the model's axes); the card's axes are the model's reflected and the triangles keep the order
  // they were given, so a shape wound outward as the model's are has a NEGATIVE volume here, a shape wound
  // inward a positive one, and a layer left out or counted twice shows in its size.
  const solidOf = (view, id, n = 0) => {
    const slot = view.store.slots(id)[n];
    const range = slot.mesh.getGeometryRangeAt(slot.geometry);
    const at = slot.mesh.geometry.getAttribute('position');
    const index = slot.mesh.geometry.getIndex();
    const [a, b, c] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
    let volume = 0;
    for (let i = range.indexStart; i < range.indexStart + range.indexCount; i += 3) {
      a.fromBufferAttribute(at, index.getX(i));
      b.fromBufferAttribute(at, index.getX(i + 1));
      c.fromBufferAttribute(at, index.getX(i + 2));
      volume += a.dot(b.clone().cross(c)) / 6;
    }
    return { vertices: range.vertexCount, indices: range.indexCount, volume, normals: Boolean(slot.mesh.geometry.getAttribute('normal')) };
  };

  // --- Writing only what differs ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const wallA = solid('wall-a', 0, 0, 0, 4000, 200, 3000);
    const wallB = solid('wall-b', 0, 0, 0, 2000, 200, 3000);
    const doorShape = solid('door', 0, 0, 0, 900, 300, 2100);
    const pieces = [
      piece('w1', 'wall', [0, 0, 0], wallA),
      piece('w2', 'wall', [0, 5000, 0], wallB),
      piece('d1', 'door', [1000, -50, 0], doorShape),
      piece('d2', 'door', [3000, 4950, 0], doorShape),
    ];
    view.update(pieces);
    let now = wrote(view);
    check(now.elements === 4 && now.instancesAdded === 4 && now.shapesAdded === 3, `a first update writes the four elements as four slots on three shapes (wrote ${now.elements} elements, ${now.instancesAdded} slots, ${now.shapesAdded} shapes)`);
    check(view.group.children.length === 2 && view.store.inspect().batches.every((b) => b.mesh.isBatchedMesh), 'one batched mesh for each paint used, two here');
    check(allWhereTheyAre(view, pieces), 'every element is held where it is placed');
    check(view.store.inspect().origin.x === 0 && view.store.inspect().origin.y === 0 && view.group.position.length() === 0, 'a model near zero keeps the origin at zero, so the picture is as it was');

    view.update(pieces);
    now = wrote(view);
    check(now.elements === 0 && now.matrices === 0 && now.instancesAdded === 0 && now.instancesRemoved === 0 && now.shapesAdded === 0 && now.shapesRemoved === 0, 'the same update again writes nothing');

    const copies = pieces.map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement } } }));
    view.update(copies);
    check(wrote(view).matrices === 0 && wrote(view).elements === 0, 'new objects with the same body, paint and placement write nothing');

    const moved = copies.map((p) => (p.el.id === 'w2' ? { ...p, el: { ...p.el, placement: { x: 70, y: 5000, z: 0 } } } : p));
    view.update(moved);
    now = wrote(view);
    check(now.elements === 1 && now.matrices === 1 && now.instancesAdded === 0 && now.shapesAdded === 0, `one wall moved writes one matrix (wrote ${now.matrices})`);
    check(allWhereTheyAre(view, moved), 'and it is where it moved to');

    const longer = moved.map((p) => (p.el.id === 'w1' ? { ...p, shape: solid('wall-a2', 0, 0, 0, 4500, 200, 3000) } : p));
    view.update(longer);
    now = wrote(view);
    check(now.shapesAdded === 1 && now.shapesRemoved === 1 && now.instancesAdded === 1 && now.instancesRemoved === 1, 'a wall whose body changed gets the new shape, and the old shape goes with its last slot');
    check(allWhereTheyAre(view, longer), 'and every element is still where it is placed');

    const lessOne = longer.filter((p) => p.el.id !== 'd2');
    view.update(lessOne);
    now = wrote(view);
    check(now.dropped === 1 && now.instancesRemoved === 1 && now.shapesRemoved === 0 && !view.store.has('d2'), 'an element left out is dropped, and the door shape stays for the other door');
    view.update(lessOne.filter((p) => p.el.id !== 'd1'));
    check(wrote(view).shapesRemoved === 1 && view.store.inspect().batches.length === 1, 'the last door going takes the shape, and then its batch');

    view.update([...lessOne, { ...piece('x1', 'wall', [0, 0, 0], null) }]);
    check(!view.store.has('x1'), 'a piece without a shape is not drawn');
    view.update([]);
    check(view.store.inspect().elements === 0 && view.group.children.length === 0 && view.store.inspect().origin === null, 'updating with nothing empties the store, and the origin goes');
  }

  // --- Parts, and a part's paint changing ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const layered = piece('l1', 'wall', [0, 0, 0], twoParts('layers', ['glass', 'timber']));
    view.update([layered]);
    check(view.store.inspect().batches.length === 2 && view.store.inspect().batches.every((b) => b.instances === 1), 'a shape of two parts in two paints is two slots in two batches');
    check(allWhereTheyAre(view, [layered]), 'each part is where it is placed');
    material.glass = 'timber';
    view.update([layered]);
    const now = wrote(view);
    check(view.store.inspect().batches.length === 1 && now.instancesAdded === 1 && now.instancesRemoved === 2, `parts that end up in one paint become one slot: the two old slots go and one comes (added ${now.instancesAdded}, removed ${now.instancesRemoved})`);
    check(view.store.slots('l1').length === 1 && view.store.slots('l1')[0].parts.join() === '0,1' && allWhereTheyAre(view, [layered]), 'and the one slot has both parts, where they were');
    material.glass = 'glass';
    view.update([layered]);
    check(view.store.slots('l1').length === 2 && allWhereTheyAre(view, [layered]), 'and when the paints differ again there are two slots');
  }

  // --- One slot for an element and a paint: the card is asked for fewer items ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    // Five layers in two paints: glass, timber, glass, timber, glass. Two elements of one body.
    const five = ['glass', 'timber', 'glass', 'timber', 'glass'];
    const a = piece('c1', 'wall', [0, 0, 0], layered('curtain', five));
    const b = piece('c2', 'wall', [0, 3000, 0], layered('curtain', five));
    view.update([a, b]);
    const slots = view.store.slots('c1');
    const now = wrote(view);
    check(slots.length === 2 && slots[0].parts.join() === '0,2,4' && slots[1].parts.join() === '1,3', 'an element of five layers in two paints is two slots, each with the layers of its paint');
    check(now.instancesAdded === 4 && now.shapesAdded === 2, `two such elements are four slots on two shapes (${now.instancesAdded} slots, ${now.shapesAdded} shapes)`);
    check(allWhereTheyAre(view, [a, b]), 'and each slot is where its first layer is placed');
    const glass = solidOf(view, 'c1', 0);
    const timber = solidOf(view, 'c1', 1);
    check(glass.vertices === 24 && glass.indices === 108 && timber.vertices === 16 && timber.indices === 72, `the layers of a paint are joined: three boxes are ${glass.vertices} corners and ${glass.indices} indices, two are ${timber.vertices} and ${timber.indices}`);
    const near1 = (v, w) => Math.abs(v - w) < Math.max(1, Math.abs(w)) * 1e-5;
    check(near1(glass.volume, -3 * 500 * 100 * 2000) && near1(timber.volume, -2 * 500 * 100 * 2000), "and the joined triangles keep the model's winding (outward in the model, so a negative volume in the card's reflected axes), the layers each there once");
    check(!glass.normals && !timber.normals, 'no direction is held for any corner');
    // The same body with a layer lying differently: the paint that layer is in gets a shape of its own, the other is shared.
    const c = piece('c3', 'wall', [0, 6000, 0], layered('curtain', five, 40));
    view.update([a, b, c]);
    check(wrote(view).shapesAdded === 1 && wrote(view).instancesAdded === 2, `the same body with one layer lying differently gets its own shape for that layer's paint and shares the other (${wrote(view).shapesAdded} shape, ${wrote(view).instancesAdded} slots added)`);
    // A layer whose material has no paint of its own is drawn in its element's paint: a slot of its own beside the glass.
    const other = ['glass', 'concrete', 'glass'];
    view.update([piece('c4', 'wall', [0, 9000, 0], layered('mixed', other))]);
    check(view.store.slots('c4').length === 2 && !view.store.has('c1'), "a layer whose material has no paint of its own is drawn in its element's paint, beside the glass layers");
  }

  // --- A solid is its corners once and its indices ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const wall = piece('s1', 'wall', [0, 0, 0], solid('solid', 0, 0, 0, 4000, 200, 3000));
    view.update([wall]);
    const one = solidOf(view, 's1');
    check(one.vertices === 8 && one.indices === 36, `a box is ${one.vertices} corners and ${one.indices} indices, not a corner for every triangle's corner`);
    check(Math.abs(one.volume + 4000 * 200 * 3000) < 4000 * 200 * 3000 * 1e-5, "and its triangles keep the model's winding and enclose the whole box (a negative volume in the card's reflected axes)");
    check(!one.normals, 'with no direction held for its corners');
    check([...view.group.children].every((m) => m.material.flatShading === true && m.material.side === THREE.DoubleSide), "the paints it draws with are set to work out each face's direction and to draw both sides");
    const first = view.store.inspect().batches[0];
    check(first.vertices === 8 && first.indices === 36, 'and the batch counts the corners and indices it holds');
    // A box wound inward gives the opposite sign, so the check above would catch a winding turned over.
    const inward = Array.from(faces, (_, i) => faces[i - (i % 3) + [0, 2, 1][i % 3]]);
    const turned = piece('s2', 'wall', [0, 0, 0], { ...solid('inward', 0, 0, 0, 4000, 200, 3000), displays: [{ mesh: { positions: corners(0, 0, 0, 4000, 200, 3000), indices: inward }, parts: [] }] });
    view.update([wall, turned]);
    check(solidOf(view, 's2').volume > 0, 'a box wound inward has a positive volume there, so the sign checked is the winding');
  }

  // --- Growing, packing and the origin ---
  {
    const view = elementMeshes(THREE, paints, partPaint);
    const pieces = [];
    for (let i = 0; i < 300; i += 1) pieces.push(piece(`g${i}`, 'wall', [i * 1500, (i % 7) * 900, 0], solid(`g-body-${i % 40}`, 0, 0, 0, 1000 + (i % 40), 200, 3000)));
    for (let i = 0; i < pieces.length; i += 25) view.update(pieces.slice(0, i + 25));
    check(view.store.inspect().elements === 300 && view.store.inspect().batches[0].instances === 300, 'three hundred elements put in a few at a time are all held');
    check(allWhereTheyAre(view, pieces), 'after the batch grew, every element is where it is placed');

    // Every element takes a new body, over and over, so gaps are left and packed.
    let current = pieces;
    let packed = 0;
    for (let round = 0; round < 6; round += 1) {
      current = current.map((p, i) => ({ ...p, shape: solid(`r${round}-body-${i}`, 0, 0, 0, 1200 + i, 200, 3000) }));
      view.update(current);
      packed += wrote(view).packed;
    }
    const [batch] = view.store.inspect().batches;
    check(packed > 0 && batch.vertexTail - batch.vertices <= batch.vertexRoom / 4, `gaps from changed bodies are packed (packed ${packed} times; ${batch.vertexTail - batch.vertices} corners of gaps in room for ${batch.vertexRoom})`);
    check(allWhereTheyAre(view, current), 'after packing, every element is where it is placed');
  }
  {
    // Past 65,535 corners a batch's indices need 32 bits: the library makes them again as the batch grows,
    // and what was written before must still draw the same shape.
    const view = elementMeshes(THREE, paints, partPaint);
    const many = [];
    for (let i = 0; i < 9000; i += 1) many.push(piece(`m${i}`, 'wall', [(i % 100) * 1200, Math.floor(i / 100) * 400, 0], solid(`m-body-${i}`, 0, 0, 0, 1000 + (i % 97), 200, 3000)));
    for (let i = 0; i < many.length; i += 1000) view.update(many.slice(0, i + 1000));
    const [batch] = view.store.inspect().batches;
    check(batch.vertices === 72000 && batch.mesh.geometry.getIndex().array instanceof Uint32Array, `a batch of ${batch.vertices} corners holds its indices in 32 bits`);
    const volume = (id, i) => (1000 + (i % 97)) * 200 * 3000;
    check([0, 4999, 8999].every((i) => Math.abs(solidOf(view, `m${i}`).volume + volume(`m${i}`, i)) < volume(`m${i}`, i) * 1e-5), 'and the shapes written before and after it grew past 16 bits are the shapes put in');
    check(allWhereTheyAre(view, many.filter((_, i) => i % 50 === 0)), 'and each of them is where it is placed');
  }
  {
    // A site far from zero: near shapes take the origin off their placement, shapes in the model's own coordinates off their corners.
    const view = elementMeshes(THREE, paints, partPaint);
    const base = 1.7e6;
    const pieces = [
      piece('n1', 'wall', [base, base + 2000, 0], solid('near', 0, 0, 0, 3000, 200, 3000)),
      piece('n2', 'wall', [base + 8000, base, 3000], solid('near', 0, 0, 0, 3000, 200, 3000)),
      piece('f1', 'wall', [0, 0, 0], solid('far-1', base + 100, base + 5000, 0, 4000, 200, 3000)),
      piece('f2', 'wall', [0, 0, 3000], solid('far-2', base + 6000, base + 5000, 0, 4000, 200, 3000)),
    ];
    view.update(pieces);
    const { origin } = view.store.inspect();
    check(origin && Math.abs(origin.x - base) < 20000 && Math.abs(origin.y - base) < 20000, `the origin is taken at the model's middle (${origin?.x}, ${origin?.y}, ${origin?.z})`);
    check(origin && origin.x % 1000 === 0 && origin.y % 1000 === 0 && origin.z % 1000 === 0, 'in whole metres');
    check(allWhereTheyAre(view, pieces), 'a model 1.7 km from zero has every element where it is placed');
    const closeIn = [...view.group.children].every((m) => m.geometry.getAttribute('position').array.every((v) => Math.abs(v) < 20000));
    check(closeIn, 'and no corner is held more than 20 m from the origin, so it keeps its millimetres');

    // The model moves 8 km away: the origin is taken again, and nothing moves.
    const away = pieces.map((p) => ({ ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + 8e6 } } }));
    view.update(away);
    const again = view.store.inspect();
    check(again.last.rebuilt === 1 && Math.abs(again.origin.x - (origin.x + 8e6)) < 20000, 'when the model\'s middle drifts over a kilometre from the origin, the origin is taken again');
    check(allWhereTheyAre(view, away), 'and every element is where it is placed');
    view.update(away);
    check(wrote(view).elements === 0 && wrote(view).rebuilt === 0, 'and the next identical update writes nothing');
  }
  {
    // Two feeders: each owns its elements, and an update of one leaves the other's alone.
    const view = elementMeshes(THREE, paints, partPaint);
    const one = [piece('a1', 'wall', [0, 0, 0], solid('s', 0, 0, 0, 1000, 200, 3000))];
    const two = [piece('b1', 'door', [2000, 0, 0], solid('d', 0, 0, 0, 900, 300, 2100))];
    view.store.sync(one, 'level');
    view.store.sync(two, 'far');
    view.store.sync([], 'level');
    check(!view.store.has('a1') && view.store.has('b1'), 'an update for one owner drops only that owner\'s elements');
    view.store.clear();
    check(view.store.inspect().elements === 0, 'clearing takes everything');
  }
  {
    // A feeder that brings its elements in as they arrive (putMany) and takes some away (dropMany); who holds an element
    // (ownerOf); what the held elements reach (extent).
    const view = elementMeshes(THREE, paints, partPaint);
    const { store } = view;
    check(store.extent() === null && store.ownerOf('x') === undefined, 'a store with nothing held has no extent and no owner for anything');
    const first = [piece('m1', 'wall', [0, 0, 0], solid('s', 0, 0, 0, 1000, 200, 3000)), piece('m2', 'wall', [4000, 0, 3000], solid('s', 0, 0, 0, 1000, 200, 3000))];
    store.putMany(first, 'model');
    check(store.has('m1') && store.has('m2') && store.ownerOf('m1') === 'model', 'putMany puts the pieces it is given for its owner');
    const reach = store.extent();
    check(reach.min.join() === '0,0,0' && reach.max.join() === '5000,200,6000', `the extent is the held shapes' box in model mm, z up (${reach.min}, ${reach.max})`);
    store.putMany([piece('m3', 'door', [9000, 3000, 0], solid('d', 0, 0, 0, 900, 300, 2100))], 'model');
    check(store.has('m1') && store.has('m3'), 'a later putMany drops nothing');
    check(store.extent().max.join() === '9900,3300,6000', 'and the extent grows with what is put');
    // Another owner takes an element over; the first owner's putMany of the rest leaves it where it is.
    store.sync([piece('m1', 'wall', [0, 100, 0], solid('s', 0, 0, 0, 1000, 200, 3000))], 'level');
    check(store.ownerOf('m1') === 'level' && store.ownerOf('m2') === 'model', 'an element another owner put belongs to that owner');
    store.dropMany(['m2', 'm3', 'nothing']);
    check(!store.has('m2') && !store.has('m3') && store.has('m1'), 'dropMany drops each element named, and one that is not held is no fault');
    check(store.extent().max.join() === '1000,300,3000', 'and the extent shrinks with what is dropped');
    store.dropMany(['m1']);
    check(store.extent() === null && store.inspect().elements === 0, 'with everything dropped the extent is null');
  }
  return results;
}
// --- the 3D store's checks, end ---

// The 3D view's pictures (app/core/view3d/compare.js, piece A117): the elements drawn by the view and by a
// reference view that holds an item for every part with corners of its own, from the same camera, in a
// canvas of its own in Anna's page (so in the test's browser, which draws in software). With the library's
// per-frame sort off every pixel must be equal; with it on, as the page draws, a pixel may differ only
// where the reference's own picture depends on the draw order. Self-contained, like storeChecks, so that
// it runs inside the page (`pictureChecks.toString()`).
async function pictureChecks(THREE, elementMeshes, compare) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  // Boxes, wound outward, as plain lists (as the page's shapes come from JSON).
  const faces = [0, 3, 1, 0, 2, 3, 4, 7, 6, 4, 5, 7, 0, 5, 4, 0, 1, 5, 2, 7, 3, 2, 6, 7, 0, 6, 2, 0, 4, 6, 1, 7, 5, 1, 3, 7];
  const box = (x, y, z, w, d, h) => {
    const out = [];
    for (const zz of [z, z + h]) for (const yy of [y, y + d]) for (const xx of [x, x + w]) out.push(xx, yy, zz);
    return out;
  };
  const solid = (body, w, d, h) => ({ body, bounds: { min: [0, 0, 0], max: [w, d, h] }, displays: [{ mesh: { positions: box(0, 0, 0, w, d, h), indices: [...faces] }, parts: [] }] });
  // A wall of layers (each [material, thickness]) across its thickness, the layers' faces touching.
  const layered = (body, length, layers, h) => {
    const positions = [];
    const indices = [];
    const parts = [];
    let across = 0;
    layers.forEach(([material, thickness], n) => {
      positions.push(...box(0, across, 0, length, thickness, h));
      indices.push(...faces.map((i) => i + n * 8));
      parts.push({ material, outline: [[0, across], [length, across]], triangles: [n * 12, 12] });
      across += thickness;
    });
    return { body, bounds: { min: [0, 0, 0], max: [length, across, h] }, displays: [{ mesh: { positions, indices }, parts }] };
  };
  const piece = (id, kind, x, y, shape) => ({ el: { id, kind, placement: { x, y, z: 0 } }, shape });
  // Plain walls, and doors that overlap them, in rooms 14 m by 10 m.
  const rooms = (n) => {
    const out = [];
    for (let i = 0; i < n; i += 1) {
      for (let j = 0; j < n; j += 1) {
        const [dx, dy, t] = [i * 14000, j * 10000, `${i}.${j}`];
        out.push(piece(`a${t}`, 'wall', dx, dy, solid('long', 12000, 200, 3000)), piece(`b${t}`, 'wall', dx, dy + 7800, solid('long', 12000, 200, 3000)));
        out.push(piece(`c${t}`, 'wall', dx, dy + 200, solid('side', 200, 7600, 3000)), piece(`d${t}`, 'wall', dx + 11800, dy + 200, solid('side', 200, 7600, 3000)));
        out.push(piece(`e${t}`, 'door', dx + 2500, dy - 50, solid('door', 900, 300, 2100)), piece(`f${t}`, 'door', dx + 9000, dy + 7750, solid('door', 900, 300, 2100)));
      }
    }
    return out;
  };
  // Walls of layers in three materials; the paints are made in the order gypsum, frame, cladding, so the
  // default layers first use them in the order of their ids and `backwards` first uses them against it.
  const walls = (n, backwards = false) => {
    const out = [];
    const layers = backwards
      ? [['cladding', 20], ['frame', 90], ['gypsum', 13], ['gypsum', 6], ['frame', 40]]
      : [['gypsum', 13], ['frame', 90], ['gypsum', 13], ['cladding', 20], ['gypsum', 6]];
    for (let i = 0; i < n; i += 1) for (let j = 0; j < n; j += 1) out.push(piece(`l${i}.${j}`, 'wall', i * 5000, j * 1800, layered(`layered-${i % 4}`, 4000 + (i % 4) * 500, layers, 2700)));
    return out;
  };
  const renamed = (pieces, round, every = 1) => pieces.map((p, i) => (i % every === 0 ? { ...p, shape: { ...p.shape, body: `${p.shape.body}~${round}` } } : p));
  const moved = (pieces) => pieces.map((p, i) => (i === 0 ? { ...p, el: { ...p.el, placement: { ...p.el.placement, x: p.el.placement.x + 50 } } } : p));
  const rooming = { camera: [-20000, 60000, 90000], look: [35000, 0, 25000] };
  const walling = { camera: [-8000, 22000, 34000], look: [32000, 0, 10000] };
  const same = (label, steps, target) => {
    const r = compare(THREE, elementMeshes, steps, target);
    check(r.drawn > 1000, `${label}: something is drawn (${r.drawn} pixels)`);
    check(r.differing === 0, `${label}: every pixel equal (${r.differing} differ, largest ${r.largest} of 255${r.differing ? `, first at ${JSON.stringify(r.where.slice(0, 3))}` : ''})`);
    const s = r.sorted;
    check(s.outside === 0, `${label}: with the sort on, no difference outside the reference's own order-dependent pixels (${s.differing} differ, ${s.ties} are ties, ${s.outside} outside${s.outside ? `, first at ${JSON.stringify(s.where.slice(0, 3))}` : ''})`);
  };
  const a = rooms(5);
  same('walls and doors that overlap them', [a], rooming);
  same('the same, one wall moved after the first picture', [a, moved(a)], rooming);
  same('the same, put in 20 at a time and its shapes replaced twice', [a.slice(0, 20), a.slice(0, 40), a, renamed(a, 0), renamed(a, 1)], rooming);
  const b = walls(8);
  same('walls of five layers in three materials, the layers of a paint joined', [b], walling);
  same('the same, put in 12 at a time and its shapes replaced twice', [b.slice(0, 12), b.slice(0, 24), b, renamed(b, 0), renamed(b, 1)], walling);
  same('the same, one wall moved after the first picture', [b, moved(b)], walling);
  same('the same, every third shape replaced (the slots freed are given out again)', [b, renamed(b, 0, 3), renamed(renamed(b, 0, 3), 1, 2)], walling);
  same('the same, every third wall put in after the others', [b.filter((_, i) => i % 3 !== 0), b], walling);
  const c = walls(8, true);
  same('walls whose layers first use the paints against the order of their ids', [c], walling);
  same('the same, put in 12 at a time and its shapes replaced twice', [c.slice(0, 12), c.slice(0, 24), c, renamed(c, 0), renamed(c, 1)], walling);
  return results;
}

// --- the whole model's checks, begin ---
// The whole model's keeper (app/core/view3d/whole.js, piece A118): how it reads a model by cell from the
// server, and keeps itself right, against a server of its own made here (the routes' answers, with every
// request counted). Self-contained like storeChecks, so that it runs inside the page
// (`wholeChecks.toString()`) and under Node.
async function wholeChecks(createWhole, cellGroups, paced) {
  const results = [];
  const check = (ok, label) => results.push({ ok: Boolean(ok), label });
  const BASE = '/api/projects/p/models/m';
  // A server of 600 cells in a row of 30 by 20, elements in some of them, three of them sharing one display.
  const cells = [];
  for (let x = 0; x < 30; x += 1) for (let y = 0; y < 20; y += 1) cells.push([x, y]);
  const mesh = (n) => ({ positions: [0, 0, 0, n, 0, 0, 0, n, 0], indices: [0, 1, 2] });
  const listed = (id, cell, display = `d-${id}`, body = `b-${id}`) => ({
    id, kind: 'wall', level: 'L1', elevation: 'length:q0:6400000', placement: { x: cell[0] * 5000, y: cell[1] * 5000, z: 0 },
    seated: true, body, bounds: { min: [0, 0, 0], max: [10, 10, 10] }, displays: [{ lod: 0, deviation: 0, id: display }, { lod: 1, deviation: 5, id: `${display}-coarse` }],
  });
  const model = new Map(); // id -> { listed, cell }
  const put = (id, cell, display, body) => model.set(id, { listed: listed(id, cell, display, body), cell });
  for (let n = 0; n < 40; n += 1) put(`E${n}`, cells[n * 15], n < 3 ? 'shared' : undefined);
  const asked = [];
  let running = 0;
  let most = 0;
  const lacking = new Set(); // display hashes the server no longer has (a rebuild since the cells answer): they come back as `missing`
  let onMissing = () => {}; // called with the hashes a displays answer lacked, to change the model as a rebuild would
  const broken = new Map(); // path -> how many more times it answers 500 before it answers
  const signals = new Map(); // path -> the abort signals its requests were handed
  const slow = new Map(); // path -> a promise it waits for
  // What the server says of `path` now; an answer is worked out when the request arrives and may be held back.
  const answer = (path) => {
    if (path === `${BASE}/cells/occupied`) return { through: 7, cells: [...new Set([...model.values()].map(({ cell }) => cell.join(':')))].map((c) => c.split(':').map(Number)) };
    if (path.startsWith(`${BASE}/cells?cells=`)) {
    const wanted = new Set(path.split('=')[1].split(','));
    return { through: 7, elements: [...model.values()].filter(({ cell }) => wanted.has(cell.join(':'))).map(({ listed: l }) => l).sort((a, b) => (a.id < b.id ? -1 : 1)) };
    }
    if (path.startsWith(`${BASE}/displays?hashes=`)) {
      // The batch route: { found: display by hash, missing: the hashes it has not }; a hash it lacks costs only that display.
      const hashes = path.split('=')[1].split(',');
      if (hashes.length > 64) throw Object.assign(new Error('too many'), { status: 400 });
      const missing = hashes.filter((hash) => lacking.has(hash));
      const found = hashes.filter((hash) => !lacking.has(hash));
      if (missing.length > 0) onMissing(missing); // after the answer is worked out, as a rebuild that came after it
      return {
        found: Object.fromEntries(found.map((hash) => [hash, { mesh: mesh(hash.length), parts: [], outline: [] }])),
        missing,
      };
    }
    if (path.startsWith(`${BASE}/shape/`)) {
    const id = path.split('/').pop().split('?')[0];
    const have = model.get(id);
    if (!have) throw Object.assign(new Error('not found'), { status: 404 });
    const l = have.listed;
    return {
      built: { input: `h-${id}`, level: l.level, elevation: l.elevation, placement: l.placement, cells: [have.cell], result: { shape: { body: l.body, bounds: l.bounds, displays: l.displays } } },
      display: { mesh: mesh(l.displays[0].id.length), parts: [], outline: [] },
    };
    }
    if (path.startsWith(`${BASE}/record/`)) return { kind: 'wall', placement: { x: 0, y: 0, z: 0 } };
    throw new Error(`the test server has no ${path}`);
  };
  const server = async (path, options) => {
    asked.push(path);
    if (options?.signal) signals.set(path, [...(signals.get(path) ?? []), options.signal]);
    running += 1;
    most = Math.max(most, running);
    try {
      if (broken.get(path) > 0) {
        broken.set(path, broken.get(path) - 1);
        throw Object.assign(new Error('the server failed'), { status: 500 });
      }
      const reply = answer(path);
      await Promise.resolve();
      if (slow.has(path)) await slow.get(path);
      return reply;
    } finally {
      running -= 1;
    }
  };
  const made = [];
  const make = (entry) => {
    made.push(entry.id);
    return { el: { id: entry.id, kind: entry.kind, placement: entry.placement }, shape: { body: entry.body, bounds: entry.bounds, displays: [entry.display] } };
  };
  const wait = async (until) => {
    for (let n = 0; n < 2000 && !until(); n += 1) await new Promise((done) => setTimeout(done, 0));
    return until();
  };

  // The cells in groups, nearest the middle first.
  const groups = cellGroups(cells);
  check(groups.length === 3 && groups[0].length === 256 && groups[2].length === 600 - 512, 'the 600 cells come in groups of at most 256');
  check(new Set(groups.flat().map((c) => c.join(':'))).size === 600, 'every cell is in a group once');
  const middle = [14.5, 9.5];
  const away = (c) => Math.hypot(c[0] - middle[0], c[1] - middle[1]);
  check(Math.max(...groups[0].map(away)) <= Math.min(...groups[2].map(away)), 'the first group is the cells nearest the middle');
  check(cellGroups([]).length === 0, 'no cells, no groups');

  // Asking for a frame as often as things arrive, but a frame at most every 250 ms (a fake clock and timer).
  {
    let clock = 0;
    const timers = [];
    let ran = 0;
    const ask = paced(() => { ran += 1; }, 250, () => clock, (work, ms) => timers.push({ work, at: clock + ms }));
    ask();
    ask();
    ask();
    check(ran === 1 && timers.length === 1, 'the first ask runs at once, and the ones that follow soon after are one ask held back');
    clock = 100;
    ask();
    check(timers.length === 1, 'and more asks in the same wait add none');
    clock = 250;
    timers.shift().work();
    check(ran === 2, 'the held ask runs when the time is up, so the last one is not lost');
    clock = 600;
    ask();
    check(ran === 3 && timers.length === 0, 'an ask after a quiet spell runs at once');
    clock = 650;
    ask(true);
    check(ran === 4, 'an urgent ask is not held back');
  }

  // A whole load.
  let arrivals = 0;
  const whole = createWhole({ get: server, make, kindOf: () => undefined, changed: () => { arrivals += 1; } });
  await whole.load(BASE);
  check(whole.pieces.size === 40 && made.length === 40, `all 40 elements of the model become pieces (${whole.pieces.size}), each made once (${made.length})`);
  const figures = whole.stats();
  check(figures.settled && figures.failed === 0 && figures.error === null, 'the load ends settled with nothing failed');
  check(figures.cells === 40 && figures.groups === 1 && figures.groups_done === 1, `it read the ${figures.cells} occupied cells in ${figures.groups} group`);
  check(figures.displays_fetched === 38, `a display three elements share is fetched once: 38 of 40 (${figures.displays_fetched})`);
  const askedFor = asked.filter((path) => path.includes('/displays?')).flatMap((path) => path.split('=')[1].split(','));
  check(askedFor.length === 38 && new Set(askedFor).size === 38, 'and the server was asked for each display once');
  check(asked.filter((path) => path.includes('/displays?')).every((path) => path.split('=')[1].split(',').length <= 32), 'at most 32 to a request');
  check(figures.requests === asked.length && figures.requests === 1 + 1 + 2, `requests counted: ${figures.requests} (occupied, one group, two batches of displays)`);
  check(most <= 6, `never more than 6 requests at once (${most})`);
  check(arrivals > 0 && figures.first_piece !== null && figures.first_piece >= 0, 'it said when something arrived and when the first piece did');
  check(whole.box && whole.box.min[0] === 0 && whole.box.min[1] === 0 && whole.box.max[0] === 0 + (cells[39 * 15][0] + 1) * 5000, 'the occupied cells make a box in plan');
  let taken = whole.take();
  check(taken.dirty.length === 40 && taken.gone.length === 0, 'take gives the 40 new pieces');
  check(whole.take().dirty.length === 0, 'and gives them once');
  whole.giveBack(taken);
  check(whole.take().dirty.length === 40, 'a piece given back is given again');

  // The same model read again makes nothing again.
  made.length = 0;
  await whole.reload();
  check(made.length === 0 && whole.take().dirty.length === 0, 'reading every cell again changes nothing when nothing changed');
  check(whole.stats().reloads === 1 && whole.pieces.size === 40, 'and loses nothing');

  // One element moved: only it is made again; one deleted on the server: a reload drops it.
  model.set('E5', { ...model.get('E5'), listed: { ...model.get('E5').listed, placement: { x: 1, y: 2, z: 3 }, body: 'b-E5-new' } });
  made.length = 0;
  await whole.refresh(['E5']);
  taken = whole.take();
  check(made.length === 1 && made[0] === 'E5' && taken.dirty.join() === 'E5', 'a refresh of one element makes that piece and no other');
  check(whole.pieces.get('E5').el.placement.x === 1 && whole.pieces.get('E5').shape.body === 'b-E5-new', 'with what the server now says');
  await whole.refresh(['E5']);
  check(whole.take().dirty.length === 0, 'a refresh that finds the same makes nothing');
  model.delete('E9');
  await whole.reload();
  taken = whole.take();
  check(taken.gone.join() === 'E9' && !whole.pieces.has('E9') && whole.pieces.size === 39, 'a reload removes an element the server no longer has');
  await whole.refresh(['E10']);
  check(whole.take().dirty.length === 0, 'a refresh of an element that did not change makes nothing');
  await whole.refresh(['NOPE']);
  check(whole.stats().failed === 0 && whole.pieces.size === 39, 'a refresh of an element the server has none of is not a failure');
  const before = asked.length;
  await whole.refresh([...model.keys()].concat(Array.from({ length: 30 }, (_, n) => `X${n}`)));
  check(asked.slice(before).some((path) => path.includes('/cells?cells=')) && !asked.slice(before).some((path) => path.includes('/shape/')), 'a refresh of more than 24 elements reads the cells again instead');

  // A deletion while its refresh is on its way stays a deletion.
  let letGo;
  slow.set(`${BASE}/shape/E11?lod=0`, new Promise((done) => { letGo = done; }));
  const pending = whole.refresh(['E11']);
  whole.remove('E11');
  letGo();
  await pending;
  slow.clear();
  check(!whole.pieces.has('E11'), 'an element deleted while its refresh is on its way is not brought back');
  whole.take();

  // One display the server no longer has (the model was built again since the cells answer) costs that display only:
  // the elements of the others in its batch are made, and the ones it belonged to are asked for again, their cells
  // read once more for their new hashes, so a rebuild between the two answers loses nothing.
  lacking.add('d-E20');
  onMissing = () => {
    onMissing = () => {};
    lacking.delete('d-E20');
    model.set('E20', { ...model.get('E20'), listed: { ...model.get('E20').listed, displays: [{ lod: 0, deviation: 0, id: 'd-E20-rebuilt' }], body: 'b-E20-rebuilt' } });
  };
  await whole.load(BASE);
  const rebuilt = whole.stats();
  check(whole.pieces.size === model.size && whole.pieces.get('E20')?.shape.body === 'b-E20-rebuilt', 'an element whose display hash went stale is asked for again and comes with its new display');
  check(rebuilt.stale === 1 && rebuilt.failed === 0 && rebuilt.error === null, `and nothing failed: one stale display, none failed (${rebuilt.stale}, ${rebuilt.failed})`);
  check(asked.filter((path) => path.startsWith(`${BASE}/cells?cells=`)).length >= 2, 'it read the cells once more for the new hash');

  // A hash that stays missing (the element is bad on the server) is asked for a bounded number of times, then counted
  // failed and named; the others of its batch are held (a missing hash no longer fails its whole batch).
  lacking.add('d-E21');
  const before21 = asked.length;
  await whole.load(BASE);
  const lost = whole.stats();
  check(lost.failed === 1 && /E21/.test(lost.error) && lost.stale >= 1, `a display that stays missing is counted failed and named (${lost.failed}: ${lost.error})`);
  check(whole.pieces.size === model.size - 1 && !whole.pieces.has('E21') && whole.pieces.has('E20') && whole.pieces.has('E22'), 'and every other element of its batch is held');
  check(asked.slice(before21).filter((path) => path.startsWith(`${BASE}/cells?cells=`)).length <= 1 + 2, 'asked again a bounded number of times (the cells at most three times in all)');
  lacking.clear();
  await whole.reload();
  check(whole.pieces.size === model.size, 'a later reading, the display being there, brings them all');

  // A request that fails in a way that may pass is tried again after waits that double.
  {
    const waits = [];
    const wait = async (ms) => { waits.push(ms); };
    const patient = createWhole({ get: server, make, changed: () => {}, sleep: wait });
    broken.set(`${BASE}/cells/occupied`, 3);
    await patient.load(BASE);
    check(patient.pieces.size === model.size && patient.stats().error === null, 'a cells list that fails three times and then answers is read');
    check(waits.join() === '500,1000,2000' && patient.stats().retries === 3, `after waits that double: ${waits.join(', ')} ms`);
    waits.length = 0;
    broken.set(`${BASE}/cells/occupied`, 9);
    await patient.load(BASE);
    check(patient.pieces.size === 0 && /server failed/.test(patient.stats().error ?? '') && waits.length === 3, 'one that never answers is given up after the fourth try, with the error kept');
    broken.clear();
    // A refusal is not tried again.
    waits.length = 0;
    await patient.load(BASE);
    await patient.refresh(['NOPE']);
    check(waits.length === 0, 'a 404 is not tried again');
  }

  // A group of cells that fails for good is counted and shown, and the other groups are read all the same.
  // 260 more elements give the model 300 occupied cells: two groups.
  for (let n = 0; n < 260; n += 1) put(`G${n}`, cells[n * 2 + 1]);
  {
    const waits = [];
    const sturdy = createWhole({ get: server, make, changed: () => {}, sleep: async (ms) => { waits.push(ms); } });
    await sturdy.load(BASE);
    const all = sturdy.pieces.size;
    const groupsNow = cellGroups([...new Set([...model.values()].map(({ cell }) => cell.join(':')))].map((c) => c.split(':').map(Number)));
    check(groupsNow.length === 2 && all === model.size, `with ${model.size} elements the model is two groups of cells, all read (${all})`);
    const second = `${BASE}/cells?cells=${groupsNow[1].map(([x, y]) => `${x}:${y}`).join(',')}`;
    broken.set(second, 99);
    await sturdy.load(BASE);
    const partial = sturdy.stats();
    check(partial.groups_failed === 1 && partial.groups === 2 && partial.groups_done === 1 && /server failed/.test(partial.error), `a group that fails for good is counted and named, the other read (${partial.groups_failed} failed, ${partial.error})`);
    check(sturdy.pieces.size > 0 && sturdy.pieces.size < all, `and the elements of the other group are held (${sturdy.pieces.size} of ${all})`);
    check(waits.join() === '500,1000,2000', 'after the waits that double');
    check(partial.done !== null, 'and the load still ends');
    broken.delete(second);
    await sturdy.reload();
    check(sturdy.pieces.size === all && sturdy.stats().groups_failed === 0 && sturdy.stats().error === null, 'a reading again, the server answering, brings the group and forgets the failure');
    // A reading again that cannot read a group removes nothing it holds.
    broken.set(second, 99);
    await sturdy.reload();
    check(sturdy.pieces.size === all && sturdy.stats().groups_failed === 1, 'a reload that could not read a group removes none of the elements it holds');
    broken.clear();
  }
  for (let n = 0; n < 260; n += 1) model.delete(`G${n}`);

  // Letting the model go while it is being read drops what comes after.
  slow.set(`${BASE}/cells/occupied`, new Promise((done) => { letGo = done; }));
  const reading = whole.load(BASE);
  whole.clear();
  letGo();
  await reading;
  slow.clear();
  check(whole.pieces.size === 0 && !whole.settled, 'a model let go while it is being read stays let go');
  const dropped = whole.take();
  check(dropped.dirty.length === 0, 'and gives nothing new');

  // A request still in the queue dies with `clear()`, and one in flight is aborted: nothing more is asked of the server,
  // and what arrives late is not taken in. (A refresh of 12 elements is 12 requests: 6 in flight, 6 queued.)
  await whole.load(BASE);
  whole.take();
  const ids12 = ['E1', 'E2', 'E3', 'E4', 'E5', 'E6', 'E7', 'E8', 'E10', 'E12', 'E13', 'E14'];
  const holds = new Map();
  for (const id of ids12) slow.set(`${BASE}/shape/${id}?lod=0`, new Promise((done) => { holds.set(id, done); }));
  const shapesAsked = () => asked.filter((path) => path.includes('/shape/')).length;
  const shapesBefore = shapesAsked();
  signals.clear();
  const refreshing = whole.refresh(ids12);
  await wait(() => shapesAsked() - shapesBefore === 6);
  await new Promise((done) => setTimeout(done, 5));
  check(shapesAsked() - shapesBefore === 6, 'of 12 requests only 6 are asked of the server at once, the rest wait in the queue');
  const inFlight = ids12.map((id) => signals.get(`${BASE}/shape/${id}?lod=0`)?.at(-1)).filter(Boolean);
  check(inFlight.length === 6 && inFlight.every((signal) => !signal.aborted), 'the 6 in flight were handed an abort signal, not yet aborted');
  whole.clear();
  check(inFlight.every((signal) => signal.aborted), 'clear() aborts every request in flight');
  for (const done of holds.values()) done();
  await refreshing;
  await new Promise((done) => setTimeout(done, 5));
  check(shapesAsked() - shapesBefore === 6, `and the 6 that were queued are never asked of the server (${shapesAsked() - shapesBefore} asked)`);
  check(whole.pieces.size === 0 && whole.take().dirty.length === 0 && whole.stats().failed === 0, 'what arrives late is not taken in, and is not counted a failure');
  slow.clear();

  // The same when the model is let go while a load's own requests are queued: a model switch ends the old model's reading.
  {
    const groupsHeld = [];
    await whole.load(BASE);
    whole.take();
    for (const [n, id] of ids12.entries()) slow.set(`${BASE}/shape/${id}?lod=0`, new Promise((done) => { groupsHeld[n] = done; }));
    const before = shapesAsked();
    const refreshed = whole.refresh(ids12);
    await wait(() => shapesAsked() - before === 6);
    whole.load(BASE); // another model opened (here the same route): the old reading's queue is dropped
    for (const done of groupsHeld) done();
    await refreshed;
    await wait(() => whole.settled);
    check(shapesAsked() - before === 6, 'opening another model drops the old one\'s queued requests too');
    slow.clear();
  }

  // Leaving the 3D view stops the loading, and showing it again carries on.
  {
    let release;
    slow.set(`${BASE}/cells/occupied`, new Promise((done) => { release = done; }));
    const before = asked.length;
    const loading = whole.load(BASE);
    await wait(() => asked.length > before);
    const sent = signals.get(`${BASE}/cells/occupied`).at(-1);
    whole.pause();
    check(sent.aborted && whole.stats().paused && !whole.settled, 'pause() aborts the request in flight and says it is not settled');
    release();
    await loading;
    slow.clear();
    const afterPause = asked.length;
    await whole.refresh(['E5']);
    await new Promise((done) => setTimeout(done, 5));
    check(asked.length === afterPause && whole.pieces.size === 0, 'while paused nothing is asked for and nothing arrives');
    const resumed = whole.resume();
    await resumed;
    check(whole.pieces.size === model.size && whole.settled && !whole.stats().paused, `showing the view again reads the model (${whole.pieces.size} of ${model.size})`);
    check(whole.stats().error === null && whole.stats().done !== null, 'and the load ends as if it had not been stopped');

    // A pause with nothing in flight stops nothing: what was held stays, and resuming asks only for what was owed.
    whole.take();
    whole.pause();
    const quietAt = asked.length;
    model.set('E5', { ...model.get('E5'), listed: { ...model.get('E5').listed, body: 'b-E5-paused', placement: { x: 7, y: 8, z: 9 } } });
    await whole.refresh(['E5']);
    check(asked.length === quietAt && whole.pieces.size === model.size, 'a refresh asked for while paused waits, and what is held stays held');
    await whole.resume();
    check(whole.pieces.get('E5').shape.body === 'b-E5-paused', 'and is made when the view is shown again');
    // A reading again of a model held whole fetches no display it holds.
    const displaysBefore = asked.filter((path) => path.includes('/displays?')).length;
    await whole.reload();
    check(asked.filter((path) => path.includes('/displays?')).length === displaysBefore, 'a reading again does not fetch the displays of elements it holds unchanged');
  }

  // A reload that sees elements arrive meanwhile does not drop them: a refresh landed during it.
  await whole.load(BASE);
  whole.take();
  slow.set(`${BASE}/cells/occupied`, new Promise((done) => { letGo = done; }));
  const again = whole.reload();
  await new Promise((done) => setTimeout(done, 0)); // the server has been asked, and worked its answer out without N1
  put('N1', cells[3]);
  await whole.refresh(['N1']);
  letGo();
  await again;
  slow.clear();
  check(whole.pieces.has('N1'), 'an element that came by a refresh while every cell was being read again is kept');

  // Elements the page does not draw are left out and not held.
  const quiet = createWhole({ get: server, make: (entry) => (entry.id === 'E1' ? null : make(entry)), changed: () => {} });
  await quiet.load(BASE);
  check(!quiet.pieces.has('E1') && quiet.pieces.size === model.size - 1, 'an element `make` leaves out (null) is not a piece');
  return results;
}
// --- the whole model's checks, end ---

console.log('\n   The 3D view');
// Covers: app/core/view3d/ app/core/viewport3d.js app/view3d.js server/src/scene_cells.rs
//   server/src/scene_display.rs server/src/scene_displays.rs server/src/scene_occupied.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForSelector('#iso-canvas canvas');
await anna.waitForTimeout(500);
await shot(anna, 'anna-3d');
pass('the shapes draw in 3D');

// The first picture faces the model: before any drag, the middle of what is drawn is near the
// middle of the view (the camera turns to the orbit's target only when told to, and a first picture
// once looked at the model's corner, the model off to one side). The canvas as Anna's screen shows
// it is read back in her page: the extent of everything that is not the view's background, apart
// from the canvas's edge (a pixel or two of its neighbours) and the toast, which shows for a few
// seconds over its foot.
const drawnExtent = async () => {
  await anna.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await anna.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return anna.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(0, 0, flat.width, flat.height);
    const edge = 4;
    const ref = (edge * flat.width + edge) * 4; // the view's background, inside its edge
    const apart = (i) => Math.abs(pixels[i] - pixels[ref]) + Math.abs(pixels[i + 1] - pixels[ref + 1]) + Math.abs(pixels[i + 2] - pixels[ref + 2]) > 24;
    const found = { left: flat.width, right: -1, top: flat.height, bottom: -1, background: [pixels[ref], pixels[ref + 1], pixels[ref + 2]].join(',') };
    for (let y = edge; y < flat.height - edge; y += 1) {
      for (let x = edge; x < flat.width - edge; x += 1) {
        if (!apart((y * flat.width + x) * 4)) continue;
        found.left = Math.min(found.left, x);
        found.right = Math.max(found.right, x);
        found.top = Math.min(found.top, y);
        found.bottom = Math.max(found.bottom, y);
      }
    }
    return { width: flat.width, height: flat.height, ...found };
  }, png);
};
let firstPicture = await drawnExtent();
for (let tries = 0; tries < 50 && firstPicture.right < 0; tries += 1) {
  await anna.waitForTimeout(200);
  firstPicture = await drawnExtent();
}
const pictureMiddle = {
  x: (firstPicture.left + firstPicture.right) / 2 / firstPicture.width,
  y: (firstPicture.top + firstPicture.bottom) / 2 / firstPicture.height,
};
check(
  firstPicture.right >= 0 && Math.abs(pictureMiddle.x - 0.5) < 0.15 && Math.abs(pictureMiddle.y - 0.5) < 0.15,
  `the first 3D picture faces the model: what is drawn has its middle at ${(pictureMiddle.x * 100).toFixed(0)}% across and ${(pictureMiddle.y * 100).toFixed(0)}% down the view, within 15% of the middle (it spans x ${firstPicture.left} to ${firstPicture.right} of ${firstPicture.width}, y ${firstPicture.top} to ${firstPicture.bottom} of ${firstPicture.height}, against ${firstPicture.background})`,
);

// The 3D view keeps what is on the card and writes only what changed (piece A116, the scene store in
// app/core/view3d/store.js). It holds the elements the plan holds, an update with nothing changed
// writes nothing, and nothing is fed to it while the view is hidden: a change made then is applied
// by the one frame that shows the view again.
const held3d = await anna.evaluate(() => window.spare.three.stats());
check(
  held3d.elements > 0 && held3d.batches > 0 && held3d.instances >= held3d.elements && held3d.drawn.calls > 0,
  `the 3D view holds ${held3d.elements} elements as ${held3d.instances} slots in ${held3d.batches} batches, and drew ${held3d.drawn.calls} calls`,
);
await anna.evaluate(() => window.spare.three.update());
await anna.waitForFunction(
  (feeds) => {
    const now = window.spare.three.stats();
    return now.feeds > feeds && now.last.elements === 0 && now.last.matrices === 0 && now.last.instancesAdded === 0;
  },
  held3d.feeds,
);
pass('an update with nothing changed writes nothing to the 3D view');
const aFrame = () => anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
// A wait on the 3D view that, when it times out, says what the view then held: how often it fed the
// store and drew, whether it was shown and a change was noted, and the model feeder's own figures.
const view3dWait = async (what, ok, arg) => {
  try {
    await anna.waitForFunction(ok, arg);
  } catch (error) {
    const then = await anna.evaluate(() => {
      const { feeds, frames, shown, noted, feeders } = window.spare.three.stats();
      return { feeds, frames, shown, noted, model: feeders.model };
    });
    throw new Error(`FAILED: ${what}: ${error.message.split('\n')[0]}; waited with ${JSON.stringify(arg)}, the 3D view then ${JSON.stringify(then)}`);
  }
};
// Other parts of the page ask the 3D view for frames too (the model feeder asks at most every 250 ms
// while the model arrives), and a count of feeds waited for after the fact may already have been passed
// (issue #1480: a second feed came between reading the count and the failing frame, so the wait for one
// more matched it, and the wait for two more never matched). So each frame's feed is read in the page as
// that frame runs: `watchFeeds(n, fail)` notes the next `n` frames that feed the store, each when its
// first feeder (the level feeder) hands the store what it holds: the view's counts then (`during`),
// whether the store took it (`fed`), and the counts once the frame is over (`after`, read in a microtask,
// which runs before any other task can ask the view for anything). With `fail` the first of them fails:
// that feeder throws instead. `window.__feedsStop()` stops the watch before `n` frames have fed.
const watchFeeds = (count, fail = false) =>
  anna.evaluate(
    ({ count, fail }) => {
      const three = window.spare.three;
      const { store } = three;
      const real = store.sync;
      const counts = () => {
        const { feeds, frames, noted } = three.stats();
        return { feeds, frames, noted };
      };
      const seen = (window.__feedsSeen = []);
      const watching = (...args) => {
        const frame = { during: counts(), fed: false, after: null };
        seen.push(frame);
        queueMicrotask(() => {
          frame.after = counts();
        });
        if (seen.length === count) store.sync = real;
        if (fail && seen.length === 1) throw new Error('a feeder failing once');
        const done = real.apply(store, args);
        frame.fed = true;
        return done;
      };
      store.sync = watching;
      window.__feedsStop = () => {
        if (store.sync === watching) store.sync = real;
      };
    },
    { count, fail },
  );
// The frames `watchFeeds` noted, once the `count`th is over.
const feedsSeen = async (count, what) => {
  await view3dWait(what, (n) => window.__feedsSeen.length >= n && window.__feedsSeen[n - 1].after !== null, count);
  return anna.evaluate(() => window.__feedsSeen);
};
// The model has all come before the view is left, so the model feeder asks nothing more of it: its
// last ask comes at most 250 ms after the model's last answer, and the plan is shown and a frame waited
// for before the view is shown again.
await view3dWait('the model has all come before the 3D view is left', () => window.spare.three.stats().feeders.model?.settled !== false);
await anna.click('#browser [data-act="view"][data-a="l1"]');
await anna.waitForSelector('#pv-canvas');
const fedBefore = (await anna.evaluate(() => window.spare.three.stats())).feeds;
await anna.evaluate(() => window.spare.three.update());
await aFrame();
const hidden3d = await anna.evaluate(() => {
  const { feeds, frames, noted } = window.spare.three.stats();
  return { feeds, frames, noted };
});
check(hidden3d.feeds === fedBefore && hidden3d.noted, 'while the plan is shown, a change asked of the 3D view is only noted: the store is not fed');
// Nothing feeds while the view is hidden, so the first feed watched is on a frame that shows it: the first
// frame drawn, it feeds the store and the store takes it, and once that frame is over it has fed once.
// A second feed is watched for too: the frames drawn after it must not feed again.
await watchFeeds(2);
await anna.click('#browser [data-act="go"][data-a="3d"]');
const [shownAgain] = await feedsSeen(1, 'the frame that shows the 3D view again feeds it');
check(
  shownAgain.during.frames === hidden3d.frames &&
    shownAgain.during.feeds === hidden3d.feeds + 1 &&
    shownAgain.fed &&
    shownAgain.after.feeds === hidden3d.feeds + 1,
  `and the frame that shows the 3D view again feeds it once: the first frame drawn feeds the store, once (${JSON.stringify({ hidden: hidden3d, shown: shownAgain })})`,
);
// Showing the view noted nothing more than the change made while it was hidden, so the frames drawn after
// the showing one feed nothing (issue #1496: the view's own observer of the canvas noted a change when the
// view came on screen, and the next frame fed the whole store again). A few frames go by, then the view is
// turned three times, each turn a frame drawn, and the store has still been fed once.
await aFrame();
await anna.locator('#iso-canvas canvas').hover();
for (let turn = 0; turn < 3; turn += 1) {
  const drawn = (await anna.evaluate(() => window.spare.three.stats())).frames;
  await anna.mouse.wheel(0, 40);
  await view3dWait('a turn of the 3D view draws a frame', (before) => window.spare.three.stats().frames > before, drawn);
}
const afterShown = await anna.evaluate(() => {
  window.__feedsStop();
  const { feeds, frames, noted } = window.spare.three.stats();
  return { feeds, frames, noted, fedOn: window.__feedsSeen.map((frame) => frame.during.frames) };
});
check(
  afterShown.fedOn.length === 1 && afterShown.feeds === hidden3d.feeds + 1 && afterShown.frames >= shownAgain.after.frames + 3 && !afterShown.noted,
  `and no frame after it feeds again: ${afterShown.frames - shownAgain.after.frames} frames drawn since, the store fed on ${afterShown.fedOn.length} frame(s) in all (${JSON.stringify({ hidden: hidden3d, shown: shownAgain, since: afterShown })})`,
);
// A feeder that fails once does not lose the change: once that frame is over the change is still noted,
// and the next frame the view draws feeds it (here a turn of the view asks for that frame without noting
// anything new, unless another part of the page asks first).
await watchFeeds(2, true);
await anna.evaluate(() => window.spare.three.update());
const [failing] = await feedsSeen(1, 'the frame whose feeder fails');
check(failing.after.noted, `a feeder that fails once leaves the change noted (${JSON.stringify(failing)})`);
await anna.locator('#iso-canvas canvas').hover();
await anna.mouse.wheel(0, 40);
const [, nextFeed] = await feedsSeen(2, 'the next frame feeds the change');
// The very next frame drawn feeds it, the store takes it, and once that frame is over nothing is noted.
check(
  nextFeed.during.frames === failing.after.frames &&
    nextFeed.during.feeds === failing.after.feeds + 1 &&
    nextFeed.fed &&
    !nextFeed.after.noted,
  `and the next frame feeds it (${JSON.stringify({ failing, next: nextFeed })})`,
);
// The store's own checks (storeChecks, below: what it writes for a move, a new shape, a dropped
// element, growing, packing and a far origin), run in Anna's page against its own three.js and view3d.js.
const storeResults = await anna.evaluate(
  `(async () => { const THREE = await import('three'); const { elementMeshes } = await import('/view3d.js'); return (${storeChecks.toString()})(THREE, elementMeshes); })()`,
);
check(storeResults.length > 20, `the 3D store's own checks ran in the page (${storeResults.length} of them)`);
for (const { ok, label } of storeResults) check(ok, `the 3D store: ${label}`);
// The pictures (pictureChecks, above): the view's pixels against a reference view that holds an item for
// every part, drawn from the same camera in a canvas of its own: none may differ (with the sort on, none outside ties).
const pictureResults = await anna.evaluate(
  `(async () => { const THREE = await import('three'); const { elementMeshes } = await import('/view3d.js'); const { compare } = await import('/core/view3d/compare.js'); return (${pictureChecks.toString()})(THREE, elementMeshes, compare); })()`,
);
check(pictureResults.length === 30, `the 3D view's picture checks ran in the page (${pictureResults.length} of them)`);
for (const { ok, label } of pictureResults) check(ok, `the 3D picture: ${label}`);

console.log('\n   Shapes built here and on the server');
// Covers: app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
await ben.waitForFunction(() => window.spare.checked > 0, null, { timeout: 15000 });
const compared = await ben.evaluate(() => ({
  checked: window.spare.checked,
  mismatches: window.spare.mismatches,
}));
console.log(`      Ben's page compared ${compared.checked} bodies with the server's`);
if (compared.mismatches.length > 0) {
  console.log(`      bodies that differ: ${JSON.stringify(compared.mismatches).slice(0, 4000)}`);
}
check(compared.mismatches.length === 0, "every body built in the browser matches the server's");
const building = await ben.evaluate(() => ({
  viewing: window.spare.viewing,
  engine: window.spare.model.edition.engine,
}));
check(!building.viewing, `Ben's page builds the model's shapes itself, on the edition ${building.engine}`);
if (process.env.STACK_GEOMETRY === 'kernel') {
  check(building.engine === 'construct.kernel', "on the geometry kernel's edition, with the kernel's own package");
}

console.log('\n   Parameters, through the edit log');
// Covers: crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs app/core/frame.js app/core/parameters.js
// No page yet defines parameters, so Ben's page sends the two edits a parameters dialog will.
await ben.evaluate(() => {
  const definition = { id: 'P-sill', name: 'Sill height', kind: 'length', holder: 'instance', choices: [] };
  window.spare.edit('parameter.define', { definition });
  window.spare.edit('parameter.bind', { parameter: 'P-sill', categories: [300], default: '0' });
});
await ben.waitForFunction(() => window.spare.pending.length === 0);
const doorAt = await box(ben, 'D-103');
await ben.mouse.click(doorAt.x + doorAt.width / 2, doorAt.y + doorAt.height / 2);
const sill = '#pv-side input[data-chg="stackparam"][data-a="P-sill"]';
await ben.waitForSelector(sill);
check((await ben.locator('#pv-side').textContent()).includes('Doors'), 'a selected door shows its category');
check((await ben.locator(sill).inputValue()) === '0 mm', 'and its parameters in units, the default until one is set');
// Typed and committed with Enter, the way a person does it: the field sends one change, and the page
// then lets go of the field. (A made-up change event on top would send a second one when the field
// loses focus, and an undo would then only take back that copy.)
const setSill = async (value) => {
  await ben.locator(sill).fill(value);
  await ben.locator(sill).press('Enter');
};
await setSill('3 kg');
await ben.waitForFunction(() => document.getElementById('toast-m').textContent.includes('Sill height'));
pass("a wrong unit is turned back with the server's reason");
await setSill('0.15 m');
await anna.waitForFunction(() => window.spare.elements.get('D-103')?.el.props['P-sill'] === 'length:q0:960000');
pass("Anna's browser has Ben's value through the edit log, stored as its parameter's text");
await ben.waitForFunction((field) => document.querySelector(field)?.value === '150 mm', sill);
pass('and Ben sees it in units');
await shot(ben, 'ben-parameters');

console.log('\n   Undo and redo, through the edit log');
// Covers: app/core/undo.js crates/construct-api/src/cloud/undo.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
await ben.waitForSelector('#qat [data-act="stackundo"]');
pass("Ben's Undo is ready: his last change is his to undo");
// Enter committed the value and the page let go of the field, so Ctrl+Z is the page's, not the field's.
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea'));
await ben.keyboard.press('Control+z');
await ben.waitForFunction(() => window.spare.pending.length === 0);
// What Ben's page saw of its undo: the state, the last toast and the newest lines of the edit log.
console.log(
  `      Ben's page after Ctrl+Z: ${JSON.stringify(
    await ben.evaluate(() => ({
      steps: window.spare.steps,
      toast: document.getElementById('toast-m').textContent,
      focus: document.activeElement?.tagName,
      log: window.spare.log.slice(0, 3),
    })),
  )}`,
);
await anna.waitForFunction(() => window.spare.elements.get('D-103')?.el.props['P-sill'] === undefined);
pass("Ctrl+Z undoes his value, and Anna's browser follows");
await ben.waitForSelector('#qat [data-act="stackredo"]');
await ben.click('#qat [data-act="stackredo"]');
await anna.waitForFunction(() => window.spare.elements.get('D-103')?.el.props['P-sill'] === 'length:q0:960000');
pass('his Redo button puts it back, for her too');
await ben.waitForSelector('#qat [data-tl="Redo"][aria-disabled="true"]');
pass('and then there is nothing to redo');
// A second change, taken back with the quick bar's Undo button this time.
await setSill('0.2 m');
await anna.waitForFunction(() => {
  const value = window.spare.elements.get('D-103')?.el.props['P-sill'];
  return value !== undefined && value !== 'length:q0:960000';
});
await ben.click('#qat [data-act="stackundo"]');
await anna.waitForFunction(() => window.spare.elements.get('D-103')?.el.props['P-sill'] === 'length:q0:960000');
pass("his Undo button takes back a second change, and Anna's browser follows");
// Anna's own last change was deleting the wall she drew: her undo brings it back, for Ben too.
await anna.click('#qat [data-act="stackundo"]');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`), wallId);
pass("Anna's undo is her own: the wall she deleted is back on Ben's screen");
// Her next is deleting the door she had placed on it: undone, it is back on its wall.
await anna.click('#qat [data-act="stackundo"]');
await ben.waitForFunction(() =>
  [...window.spare.elements.keys()].some((id) => /^D-[0-9a-f]{8}$/.test(id)),
);
pass('her next undo puts the door back on its wall');
// Her next is placing the door. Ben takes the door first, so that undo is turned back.
const newDoor = await ben.evaluate(() =>
  [...window.spare.elements.keys()].find((id) => /^D-[0-9a-f]{8}$/.test(id)),
);
// The undo that put the door back was Anna's edit, so the door is hers for 30 s and the server
// would turn Ben away. She lets go of it the way a person does: back in the plan she picks it,
// then clicks off it.
await anna.click('#browser [data-act="view"][data-a="l1"]');
const restored = await box(anna, newDoor);
await anna.mouse.click(restored.x + restored.width / 2, restored.y + restored.height / 2);
await anna.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', newDoor);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), newDoor);
const claimedBox = await box(ben, newDoor);
await ben.mouse.click(claimedBox.x + claimedBox.width / 2, claimedBox.y + claimedBox.height / 2);
await anna.waitForFunction((id) => window.spare.claims.get(id)?.person === 'ben', newDoor);
await anna.click('#qat [data-act="stackundo"]');
await anna.waitForFunction(() =>
  document.getElementById('toast-m').textContent.includes('Ben is working on this'),
);
check(
  await anna.evaluate((id) => window.spare.elements.has(id), newDoor),
  "an undo of what someone else is working on is turned back with the server's reason, and changes nothing",
);
await shot(anna, 'anna-undo-turned-back');

console.log('\n   Types and parameters, on the page');
// Covers: crates/construct-types/ crates/construct-materials/ crates/construct-regen/src/catalog.rs
//   crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
// Ben manages them through the page's own dialogs and palette; Anna reads what the server says, from
// her own sign-in, to see that it went through the log. Each step is then undone and redone once.
const model = '/api/projects/example-1/models/arch-model';
// An answer that is not a 2xx is printed with its status and the request's ID (the server's lines
// for it carry that ID), so a read that comes back without the field a check reads says what it
// was; the answer is handed back as before.
const asAnna = async (path) => {
  const got = await anna.evaluate(
    (url) => fetch(url).then(async (r) => ({ status: r.status, request: r.headers.get('x-request-id'), text: await r.text() })),
    `${model}/${path}`,
  );
  if (got.status < 200 || got.status > 299) {
    console.log(`      ${path} answered HTTP ${got.status} (request ${got.request}): ${got.text.slice(0, 300)}`);
  }
  return JSON.parse(got.text);
};
async function until(read, ok, label) {
  for (let tries = 0; tries < 60; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}`);
}
const doorTypes = async () => {
  const got = await anna.evaluate(
    (url) => fetch(url).then(async (r) => ({ status: r.status, text: await r.text() })),
    `${model}/types?category=300`,
  );
  let body = null;
  try {
    body = JSON.parse(got.text);
  } catch {
    // Not JSON: the message below shows what came back.
  }
  if (!body || !Array.isArray(body.types)) {
    throw new Error(`types?category=300 answered HTTP ${got.status}: ${got.text.slice(0, 500)}`);
  }
  return body.types;
};
const leafWidth = (view) => view.parameters.find((p) => p.name === 'Leaf width');
const manager = '#stack-manage';
const closeDialog = async () => {
  await ben.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await ben.waitForSelector('#dlg', { state: 'hidden' });
};
const pick = async (id) => {
  await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(ben, id);
  await ben.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await ben.waitForSelector('#pv-side [data-act="stacktypes"]');
};
const openTypes = async () => {
  await ben.locator('#pv-side [data-act="stacktypes"]').click();
  await ben.waitForSelector(`${manager} select[data-key="type-category"]`);
};
const typeSection = (name) =>
  ben.locator(`${manager} section[data-type]`).filter({ has: ben.locator(`input[value="${name}"]`) });
const problemIs = async (where, label) => {
  const shownText = await ben.locator(`${manager} [data-problem="${where}"]`).textContent();
  const toast = await ben.locator('#toast-m').textContent();
  check(shownText.length > 0 && toast === shownText, label);
};
// One undo and one redo of the step just made: `read` reads it from Anna's side.
async function undoRedo(label, read, without, withIt) {
  await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
  await until(read, without, `${label}: the undo`);
  await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
  await until(read, withIt, `${label}: the redo`);
  pass(`${label}: undo takes it back and redo puts it back, as Anna reads it`);
}

// Define a parameter and bind it to doors, from the Manage tab.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stackparams"]').click();
await ben.waitForSelector(`${manager} [data-key="def-name"]`);
const catalog = await asAnna('catalog');
check(
  (await ben.locator(`${manager} [data-key="def-kind"] option`).count()) === catalog.kinds.length &&
    (await ben.locator(`${manager} [data-key^="def-cat:"]`).count()) ===
      catalog.categories.filter((c) => c.parent === null).length,
  "the kinds and the categories to bind to are the server's, not the page's",
);
await ben.locator(`${manager} [data-key="def-name"]`).fill('Leaf width');
await ben.locator(`${manager} [data-key="def-kind"]`).selectOption('length');
await ben.locator(`${manager} [data-key="def-holder"]`).selectOption('type');
await ben.locator(`${manager} [data-key="def-default"]`).fill('900');
await ben.locator(`${manager} [data-key="def-cat:300"]`).check();
await ben.locator(`${manager} [data-key="def-go"]`).click();
await ben.waitForFunction(
  (root) => document.querySelector(root).textContent.includes('Bound to Doors. Default: 900 mm.'),
  manager,
);
pass('Leaf width is defined and bound to doors with a default, and the list says so in units');
await ben.locator(`${manager} [data-key="def-name"]`).fill('Leaf width');
await ben.locator(`${manager} [data-key="def-go"]`).click();
await ben.waitForSelector(`${manager} [data-problem="define"]`);
await problemIs('define', "a second parameter of that name is refused, in the server's words, beside the form");
await closeDialog();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const leaf = async () =>
  (await asAnna('project-parameters')).parameters.find((p) => p.name === 'Leaf width');
await undoRedo(
  'Binding it',
  leaf,
  (found) => found && found.categories.length === 0,
  (found) => found && found.categories.length === 1 && found.default === '900 mm',
);
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await until(leaf, (found) => found && found.categories.length === 0, 'the bind is back before its define');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await until(leaf, (found) => found === undefined, 'the define goes');
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
await until(leaf, (found) => found && found.categories.length === 1, 'both are back');
pass('Defining it: undo takes it away and redo brings it back, bound again');

// Types of doors: make, refuse a clash, set a value, rename, copy, delete.
await pick('D-103');
await openTypes();
check((await ben.locator(`${manager} [data-key="type-category"]`).inputValue()) === '300', "the dialog opens on the selected door's category");
const make = async (name) => {
  await ben.locator(`${manager} [data-key="new-type-name"]`).fill(name);
  await ben.locator(`${manager} [data-key="new-type-make"]`).click();
};
await make('Flush');
await ben.waitForSelector(`${manager} section[data-type]`);
pass('a type of doors is made from a name');
await make('Flush');
await ben.waitForSelector(`${manager} [data-problem="new-type"]`);
await problemIs('new-type', "a second type of that name is refused in the server's words, under the field");
await closeDialog();
await undoRedo('Making a type', doorTypes, (types) => types.length === 0, (types) => types.length === 1);

await openTypes();
const value = ben.locator(`${manager} section[data-type] input[data-key^="type-value:"]`).first();
check((await value.inputValue()) === '900 mm', "a new type shows the parameter's default, in units");
await value.fill('3 kg');
await value.press('Tab');
await ben.waitForSelector(`${manager} [data-problem^="type:"]`);
await problemIs(await ben.locator(`${manager} [data-problem^="type:"]`).getAttribute('data-problem'), "a wrong unit on a type is refused in the server's words, beside the value");
await value.fill('2.4 m');
await value.press('Tab');
await ben.waitForFunction((root) => document.querySelector(`${root} [data-key^="type-value:"]`)?.value === '2400 mm', manager);
pass('a value typed in metres is shown as the server formats it');
await closeDialog();
const flushValue = async () => leafWidth((await doorTypes())[0]).shown;
await undoRedo('Setting a value on a type', flushValue, (shown) => shown === '900 mm', (shown) => shown === '2400 mm');

await openTypes();
await ben.locator(`${manager} section[data-type] input[data-key^="type-name:"]`).fill('Flush door');
await ben.locator(`${manager} section[data-type] input[data-key^="type-name:"]`).press('Tab');
await ben.waitForFunction((root) => document.querySelector(`${root} [data-key^="type-name:"]`)?.value === 'Flush door', manager);
await closeDialog();
const names = async () => (await doorTypes()).map((t) => t.name);
await undoRedo('Renaming a type', names, (found) => found.join() === 'Flush', (found) => found.join() === 'Flush door');

await openTypes();
await ben.locator(`${manager} section[data-type] [data-key^="type-copy:"]`).click();
await ben.waitForFunction((root) => document.querySelectorAll(`${root} section[data-type]`).length === 2, manager);
await closeDialog();
await undoRedo('Copying a type', names, (found) => found.length === 1, (found) => found.length === 2);

await openTypes();
await typeSection('Flush door copy').locator('[data-key^="type-delete:"]').click();
await ben.waitForFunction((root) => document.querySelectorAll(`${root} section[data-type]`).length === 1, manager);
await closeDialog();
await undoRedo('Deleting a type', names, (found) => found.length === 2, (found) => found.length === 1);

// An element's type, from the palette; the type's value reaches it.
await ben.locator('#pv-side select[data-key="element-type"]').selectOption({ label: 'Flush door' });
const door = async (id) => asAnna(`parameters/${id}`);
await until(() => door('D-103'), (view) => view.type?.name === 'Flush door' && leafWidth(view).shown === '2400 mm' && leafWidth(view).from === 'type', 'D-103 has the type');
pass("a door's type is changed from the properties palette, and it reads the type's value");
await ben.waitForFunction(() => /Leaf width\s*2400 mm/.test(document.querySelector('#pv-side').textContent));
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await undoRedo('Changing a door’s type', () => door('D-103'), (view) => view.type === null, (view) => view.type?.name === 'Flush door');

// A type in use can't be deleted: the server says so. Then a change of value reaches every element of it.
await pick('D-102');
await ben.locator('#pv-side select[data-key="element-type"]').selectOption({ label: 'Flush door' });
await until(() => door('D-102'), (view) => view.type?.name === 'Flush door', 'D-102 has the type');
await openTypes();
check((await typeSection('Flush door').locator('.small.faint').first().textContent()) === '2 elements', 'the type says how many elements are of it');
await typeSection('Flush door').locator('[data-key^="type-delete:"]').click();
await ben.waitForSelector(`${manager} [data-problem^="type:"]`);
await problemIs(await ben.locator(`${manager} [data-problem^="type:"]`).getAttribute('data-problem'), "deleting a type that is in use is refused in the server's words, beside the type");
check((await doorTypes()).length === 1, 'and the type is still there');
const flush = ben.locator(`${manager} section[data-type] input[data-key^="type-value:"]`).first();
await flush.fill('2.1 m');
await flush.press('Tab');
await until(() => door('D-103'), (view) => leafWidth(view).shown === '2100 mm', 'D-103 reads the new value');
await until(() => door('D-102'), (view) => leafWidth(view).shown === '2100 mm', 'D-102 reads the new value');
pass('one value changed on the type, and both doors of that type read it');
await closeDialog();
await ben.waitForFunction(() => /Leaf width\s*2100 mm/.test(document.querySelector('#pv-side').textContent));
pass("and Ben's properties palette shows it without being asked");
await shot(ben, 'ben-types');

console.log('\n   Levels, on the page');
// Covers: app/tools/project/levels.js crates/construct-levels/ crates/construct-api/src/cloud/levels.rs
//   crates/construct-regen/src/levels.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Ben makes and changes levels in the Manage tab's dialog and draws on one; Anna reads what the server says.
const levels = async () => asAnna('levels');
const levelSection = (name) =>
  ben.locator(`${manager} section[data-level]`).filter({ has: ben.locator(`input[value="${name}"]`) });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stacklevels"]').click();
await ben.waitForSelector(`${manager} [data-key="new-level-name"]`);
const listed = await levels();
check(
  (await ben.locator(`${manager} section[data-level]`).count()) === listed.length &&
    (await ben.locator(`${manager} [data-key="level-elevation:1"]`).inputValue()) === listed.find((l) => l.id === '1').shown,
  "the levels the old drawings stand on are listed, each elevation as the server formats it",
);
const makeLevel = async (name, elevation) => {
  await ben.locator(`${manager} [data-key="new-level-name"]`).fill(name);
  await ben.locator(`${manager} [data-key="new-level-elevation"]`).fill(elevation);
  await ben.locator(`${manager} [data-key="new-level-make"]`).click();
};
await makeLevel('Roof', '6.2 m');
await levelSection('Roof').waitFor();
check(
  (await levelSection('Roof').locator('[data-key^="level-elevation:"]').inputValue()) === '6200 mm',
  'a level is made from a name and an elevation typed in metres, shown in millimetres',
);
await makeLevel('Roof', '7 m');
await ben.waitForSelector(`${manager} [data-problem="new-level"]`);
await problemIs('new-level', "a second level of exactly that name is refused in the server's words");
const roof = (await levels()).find((l) => l.name === 'Roof');
const roofIs = (ok) => async () => ok((await levels()).find((l) => l.id === roof.id));
const roofElevation = ben.locator(`${manager} [data-key="level-elevation:${roof.id}"]`);
await roofElevation.fill('7 m');
await roofElevation.press('Tab');
await until(roofIs((found) => found.shown === '7000 mm'), (moved) => moved, 'the roof moves up');
pass('a level moves by typing its elevation beside it');
await ben.locator(`${manager} [data-key="level-delete:1"]`).click();
await ben.waitForSelector(`${manager} [data-problem="level:1"]`);
await problemIs('level:1', "deleting a level that elements are tied to is refused with the server's count");
await levelSection('Roof').locator('[data-key^="level-show:"]').click();
await closeDialog();
await ben.waitForFunction(() => document.getElementById('h-view').textContent === 'Roof plan');
await ben.waitForFunction(() => !document.querySelector('g.element[data-id="D-101"]'));
pass("showing the roof shows its plan, without Level 1's doors");
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
const roofPlan = await ben.locator('#pv-canvas').boundingBox();
await ben.mouse.click(roofPlan.x + roofPlan.width * 0.3, roofPlan.y + roofPlan.height * 0.4);
await ben.mouse.click(roofPlan.x + roofPlan.width * 0.6, roofPlan.y + roofPlan.height * 0.4);
await ben.keyboard.press('Escape');
await until(roofIs((found) => found.tied === 1), (tied) => tied, 'the wall is on the roof');
pass("a wall drawn on the roof's plan is tied to the roof, as Anna reads it");
await undoRedo('Drawing on the roof', roofIs((found) => found.tied === 1), (tied) => !tied, (tied) => tied);
await ben.click('#browser [data-act="view"][data-a="l1"]');
await ben.waitForSelector('g.element[data-id="D-101"]');
check((await ben.locator('#h-view').textContent()) === 'Level 1 plan', 'and Level 1 plan shows Level 1 again');
await shot(ben, 'ben-levels');

console.log('\n   Formulas, on the page');
// Covers: crates/construct-formulas/ crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
// A parameter given by a formula of others: defined in the Project parameters dialog, worked out by
// the server wherever it is read, shown read-only with its formula, and following its inputs.
const openParams = async () => {
  await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await ben.locator('#ribbon [data-act="stackparams"]').click();
  await ben.waitForSelector(`${manager} [data-key="def-name"]`);
};
const define = async (name, holder, { standard = '', formula = '' } = {}) => {
  await ben.locator(`${manager} [data-key="def-name"]`).fill(name);
  await ben.locator(`${manager} [data-key="def-kind"]`).selectOption('length');
  await ben.locator(`${manager} [data-key="def-holder"]`).selectOption(holder);
  await ben.locator(`${manager} [data-key="def-default"]`).fill(standard);
  await ben.locator(`${manager} [data-key="def-formula"]`).fill(formula);
  await ben.locator(`${manager} [data-key="def-cat:300"]`).check();
  await ben.locator(`${manager} [data-key="def-go"]`).click();
};
const parameterNamed = async (name) => (await asAnna('project-parameters')).parameters.find((p) => p.name === name);
// Once it is defined and bound, the page empties the form for the next one.
const formEmpty = () => ben.waitForFunction((root) => document.querySelector(`${root} [data-key="def-name"]`)?.value === '', manager);
await openParams();
await define('Jamb', 'type', { standard: '40' });
await until(() => parameterNamed('Jamb'), (found) => found && found.categories.length === 1, 'Jamb is bound');
await formEmpty();
await define('Clear', 'instance', { formula: '2*Jamb+820mm' });
const clearDef = await until(() => parameterNamed('Clear'), (found) => found && found.categories.length === 1, 'Clear is bound');
await formEmpty();
check(clearDef.formula === '2 * Jamb + 820 mm', 'a formula typed in the dialog is stored in its one spelling, by the server');
await ben.waitForFunction(
  ([root, id]) => document.querySelector(`${root} [data-formula="${id}"]`)?.textContent === 'Formula: 2 * Jamb + 820 mm',
  [manager, clearDef.id],
);
pass('and the dialog shows it');
await define('Bad', 'instance', { formula: 'Nope + 1 mm' });
await ben.waitForSelector(`${manager} [data-problem="define"]`);
check((await ben.locator(`${manager} [data-problem="define"]`).textContent()) === 'There is no parameter called Nope.', "a formula naming no parameter is refused in the server's words");
await problemIs('define', 'beside the form');
await closeDialog();

const clear = (view) => view.parameters.find((p) => p.name === 'Clear');
await until(() => door('D-103'), (view) => clear(view)?.shown === '900 mm' && clear(view).from === 'formula', 'D-103 reads its clear width');
pass("the server works the formula out for a door, as Anna reads it: 2 * 40 mm + 820 mm");
await pick('D-103');
await ben.waitForFunction((id) => document.querySelector(`#pv-side [data-formula="${id}"]`)?.textContent === '= 2 * Jamb + 820 mm', clearDef.id);
check((await ben.locator(`#pv-side input[data-a="${clearDef.id}"]`).count()) === 0, "Ben's palette shows the formula's value read-only, with its formula");

// An input the formula reads changes on the type: the value follows, for both of them.
const jambDef = await parameterNamed('Jamb');
await openTypes();
const jamb = typeSection('Flush door').locator(`input[data-key$=":${jambDef.id}"]`);
await jamb.fill('50');
await jamb.press('Enter');
await until(() => door('D-103'), (view) => clear(view).shown === '920 mm', 'the clear width follows the jamb');
pass('a value the formula reads, set on the type, reaches the formula of each door of it');
await closeDialog();
await ben.waitForFunction(() => /Clear\s*920 mm/.test(document.querySelector('#pv-side').textContent));
pass("and Ben's palette shows the new value without being asked");
await undoRedo('Setting a value a formula reads', () => door('D-103'), (view) => clear(view).shown === '900 mm', (view) => clear(view).shown === '920 mm');

// The formula itself changes in the dialog; one the server can't work out is refused beside it.
await openParams();
const formulaField = ben.locator(`${manager} [data-key="formula:${clearDef.id}"]`);
await formulaField.fill('2 * Jamb + 1 m');
await formulaField.press('Enter');
await until(() => door('D-103'), (view) => clear(view).shown === '1100 mm', 'the new formula reaches the door');
pass('a changed formula reaches every door that reads it');
// The dialog is redrawn from the server after that change. What Ben types next is kept through a
// redraw (the field is a draft), and he starts only once the dialog shows the formula the server stored.
await ben.waitForFunction(
  (id) => /2\s*\*\s*Jamb\s*\+\s*1/.test(document.querySelector(`#stack-manage p[data-formula="${id}"]`)?.textContent ?? ''),
  clearDef.id,
);
await formulaField.fill('Jamb / 0');
await formulaField.press('Enter');
await ben.waitForSelector(`${manager} [data-problem="formula:${clearDef.id}"]`);
await problemIs(`formula:${clearDef.id}`, "a formula that can't be worked out is refused in the server's words, beside the formula");
check((await door('D-103').then(clear)).shown === '1100 mm', 'and changes nothing');
await closeDialog();
await undoRedo('Changing a formula', () => door('D-103'), (view) => clear(view).shown === '920 mm', (view) => clear(view).shown === '1100 mm');
await shot(ben, 'ben-formulas');

console.log('\n   Layered walls, of a chosen type');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of a type she chooses in the wall tool's options, below the seed's floor where
// nothing else is; Ben sees it built of its type's layers, each in its material's colour. Her undo
// and redo of the draw take it away and back. Then Ben places a door on it, which cuts it on the
// kernel's edition, and changes its type's layers: both browsers build it again. Anna touches
// nothing of Ben's after that, and Ben nothing of hers before.
const onPlan = (page, x, y) =>
  page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const at = svg.createSVGPoint();
    at.x = mx;
    at.y = my;
    const screen = at.matrixTransform(svg.getScreenCTM());
    return { x: screen.x, y: screen.y };
  }, [x, y]);
const layeredTypes = await asAnna('wall-types');
check(
  ['wall-brick-veneer-90', 'wall-concrete-200', 'wall-partition-stud-90'].every((id) => layeredTypes.types.some((t) => t.id === id)),
  "the seed's model has the default wall types, made through the log",
);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
const wallTypeField = '#pv-side select[data-key="wall-type"]';
const wallTopField = '#pv-side select[data-key="wall-top"]';
await anna.waitForSelector(wallTypeField);
// An option of a closed select is never visible: it is waited for once it is in the page.
await anna.waitForSelector(`${wallTopField} option[value="2"]`, { state: 'attached' });
check(
  (await anna.locator(`${wallTypeField} option`).count()) === layeredTypes.types.length,
  "the wall tool offers the model's wall types, as the server lists them",
);
check((await anna.locator(wallTopField).inputValue()) === '2', 'and its top is the level above the plan, Level 2');
await anna.locator(wallTypeField).selectOption({ label: 'Concrete 200' });
await anna.waitForSelector('#pv-side [data-layers="wall-concrete-200"]');
check(
  (await anna.locator('#pv-side [data-layers="wall-concrete-200"] tr').count()) === 1,
  "Anna chooses Concrete 200, and the palette lists its one layer",
);
const layeredStart = await onPlan(anna, 2000, 9500);
const layeredEnd = await onPlan(anna, 5000, 9500);
await anna.mouse.click(layeredStart.x, layeredStart.y);
await anna.mouse.click(layeredEnd.x, layeredEnd.y);
const concreteWall = () =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && p.el.props['@type'] === 'wall-concrete-200')
    ?.el.id;
await ben.waitForFunction(concreteWall);
const layeredId = await ben.evaluate(concreteWall);
// How many parts a wall is drawn in: handed to the page as it is, so it takes its values as arguments.
const layeredParts = ([id, count]) =>
  document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length === count;
await ben.waitForFunction(layeredParts, [layeredId, 1]);
pass("Anna's wall appears in Ben's browser, built of its type's one layer");
const layeredRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, layeredId);
check(
  layeredRecord.recipe.args.layers.wall === 'type' &&
    layeredRecord.props['@level'] === '1' &&
    layeredRecord.props['@top.level'] === '2',
  'its record reads its layers from its type, its base tied to Level 1 and its top to Level 2',
);
const concreteMaterial = layeredTypes.materials.find((m) => m.id === 'concrete-regular');
check(
  (await ben.locator(`g.element[data-id="${layeredId}"] polygon.part`).getAttribute('style')) === `fill:${concreteMaterial.cut}`,
  "in its material's colour where the plan cuts it, as the server lists the material",
);
await shot(ben, 'ben-layered-wall');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), layeredId);
pass("Anna's undo takes the wall she drew away, in Ben's browser too");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(layeredParts, [layeredId, 1]);
await anna.waitForFunction(layeredParts, [layeredId, 1]);
pass('and her redo puts it back, built again of its type, in both browsers');

// Ben places a door on it from his own plan.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
const layeredBox = await box(ben, layeredId);
await ben.mouse.click(layeredBox.x + layeredBox.width / 2, layeredBox.y + layeredBox.height / 2);
const doorOnIt = (id) =>
  [...window.spare.elements.values()].find((p) => p.el.references?.[0]?.element === id)?.el.id;
await ben.waitForFunction(doorOnIt, layeredId);
const hostedDoor = await ben.evaluate(doorOnIt, layeredId);
await ben.keyboard.press('Escape');
await anna.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body`), hostedDoor);
pass('a door Ben places on the layered wall is hosted on it, in both browsers');
if (process.env.STACK_GEOMETRY === 'kernel') {
  const cutBy = (names) => names.some((n) => n.role === `tool(${hostedDoor}).head`);
  await until(
    async () => (await asAnna(`shape/${layeredId}`)).built.result.shape?.names ?? [],
    cutBy,
    'the server cuts the wall for the door',
  );
  await anna.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [layeredId, hostedDoor],
  );
  pass("the door cuts the wall's layers, on the server and as Anna's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the door's cut)");
}

// No page edits a wall type's layers yet, so Ben's page sends the edit a layers editor will: a
// 12.5 mm lining either side of the concrete.
const layeredHash = await anna.evaluate((id) => window.spare.elements.get(id).hash, layeredId);
const lining = { function: 'finish', thickness: '12.5 mm', material: 'plasterboard-gypsum', wraps: true };
const concreteLayers = layeredTypes.types.find((t) => t.id === 'wall-concrete-200').assembly.layers;
const linedConcrete = { core: { exterior: 1, interior: 2 }, layers: [lining, ...concreteLayers, lining] };
await ben.evaluate((assembly) => window.spare.edit('wall.type.layers', { type: 'wall-concrete-200', assembly }), linedConcrete);
await ben.waitForFunction(layeredParts, [layeredId, 3]);
await anna.waitForFunction(layeredParts, [layeredId, 3]);
pass("Ben changes the type's layers, and both browsers build the wall again of its three");
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).hash, layeredId)) === layeredHash,
  'and no wall was written: it reads its type',
);
await until(
  async () => (await asAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200').thickness,
  (thickness) => thickness === '225 mm',
  'the type is 225 mm thick',
);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the layered wall's included, matches the server's`);
}
await shot(anna, 'anna-layered-wall');

console.log('\n   Walls that meet');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
//   app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a second Concrete 200 wall from the end of the first, to make a corner: the server
// re-works the first wall's end, and both browsers take what it says (`filled`) for that wall, as
// they take it for the wall that was drawn. Then she deletes the new wall and undoes that, and
// moves it away: each time the first wall is put right, in both browsers and in a fresh load.
// Everything here is Anna's own wall, so Ben takes nothing of hers and she nothing of his.
const filledByServer = async (id) => JSON.stringify((await asAnna(`filled/${id}`)).recipe);
const filledOnPage = (page, id) => page.evaluate((w) => JSON.stringify(window.spare.elements.get(w)?.fill?.recipe), id);
const bothTake = async (id, want, label) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(([w, text]) => JSON.stringify(window.spare.elements.get(w)?.fill?.recipe) === text, [id, want]);
  }
  pass(label);
};
const freeEnd = await filledByServer(layeredId);
check((await filledOnPage(ben, layeredId)) === freeEnd, "the first wall's end is free, and both pages hold the server's filling of it");
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector(wallTypeField);
await anna.locator(wallTypeField).selectOption({ label: 'Concrete 200' });
const cornerStart = await onPlan(anna, 5000, 9500);
const cornerEnd = await onPlan(anna, 5000, 10300);
await anna.mouse.click(cornerStart.x, cornerStart.y);
await anna.mouse.click(cornerEnd.x, cornerEnd.y);
await anna.keyboard.press('Escape');
const secondWall = (first) =>
  [...window.spare.elements.values()].find((p) => p.el.props['@type'] === 'wall-concrete-200' && p.el.id !== first)?.el.id;
await ben.waitForFunction(secondWall, layeredId);
const cornerId = await ben.evaluate(secondWall, layeredId);
await until(
  async () => await filledByServer(layeredId),
  (text) => text !== freeEnd,
  "the server works the first wall's end for the wall that meets it",
);
const cornered = await filledByServer(layeredId);
await bothTake(layeredId, cornered, "a wall drawn to meet it: both pages take the server's filling of the first wall's end");
const spots = (page, id) => page.evaluate((w) => [...document.querySelectorAll(`g.element[data-id="${w}"] polygon.part`)].map((p) => p.getAttribute('points')), id);
check(
  JSON.stringify(await spots(anna, layeredId)) === JSON.stringify(await spots(ben, layeredId)),
  "and draw the first wall's layers alike",
);

// Deleted: the first wall's end is free again.
const cornerBox = await box(anna, cornerId);
await anna.mouse.click(cornerBox.x + cornerBox.width / 2, cornerBox.y + cornerBox.height / 2);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), cornerId);
await bothTake(layeredId, freeEnd, 'the corner wall deleted: both pages put the first wall right, its end free again');

// Her undo puts the corner wall back, and the first wall's end is worked again.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body`), cornerId);
await bothTake(layeredId, cornered, 'her undo brings the corner wall back, and both pages take the first wall as it was at the corner');

// Moved away: the walls no longer meet. The drag sends a move every few milliseconds; where the
// corner wall stands before it is kept for the undo below, which takes the whole drag back.
const cornerBeforeDrag = await position(anna, cornerId);
await drag(anna, cornerId, 150, 0);
await anna.mouse.up();
await bothTake(layeredId, freeEnd, 'the corner wall moved away: both pages put the first wall right again');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the joined walls included, matches the server's`);
}
const freshWalls = await signIn('ben');
await freshWalls.waitForFunction((id) => window.spare.elements.get(id)?.fill, layeredId);
check(
  (await filledOnPage(freshWalls, layeredId)) === freeEnd &&
    JSON.stringify(await spots(freshWalls, layeredId)) === JSON.stringify(await spots(anna, layeredId)),
  'a freshWalls load takes the first wall as the server has it now, and draws it as the others do',
);
await freshWalls.context().close();

console.log('\n   Wall joins and wrapping');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
//   app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna's undo of the move puts the corner wall back at the first wall's end. A joint's choice is
// kept by the wall of the lower ID, so she picks that wall and makes the joint a butt in its
// palette: both pages take the server's new filling of both walls. She lets go of it by clicking
// off, and Ben picks the same wall, gives it its own wrapping at its ends and switches which wall
// runs through: Anna's page takes each. Every body both pages built matches the server's, and a
// fresh load holds what the server has. Nobody changes what the other touched in the last 30 s.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.move');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await bothTake(layeredId, cornered, 'her undo puts the corner wall back, and both pages take the first wall at the corner again');
// One drag is one step, however many moves it sent: both pages draw the corner wall where it stood
// before the drag, and her next undo is the drawing of that wall, not another part of the drag.
for (const page of [anna, ben]) {
  await page.waitForFunction(
    ([id, x, y]) => {
      const g = document.querySelector(`g.element[data-id="${id}"]`);
      return g && Number(g.dataset.x) === x && Number(g.dataset.y) === y;
    },
    [cornerId, ...cornerBeforeDrag],
  );
}
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo');
check(
  (await anna.evaluate(() => window.spare.steps.undo?.cmd)) === 'wall.draw',
  'one undo takes the whole drag back: both pages draw the corner wall where it stood, and her next undo is the drawing of it',
);
const keeperWall = layeredId < cornerId ? layeredId : cornerId;
const otherWall = keeperWall === layeredId ? cornerId : layeredId;
const jointOn = (page, [id, other]) =>
  page.evaluate(([w, o]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.joining?.with?.[o] ?? null), [id, other]);
const bothHold = async (want, label) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(
      ([w, o, text]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.joining?.with?.[o] ?? null) === text,
      [keeperWall, otherWall, want],
    );
  }
  pass(label);
};
// A person picks a wall on the wall itself, clear of what it hosts and of the wall it meets: the
// middle of the first wall is where Ben's door stands (he placed it there by its middle), so the
// click goes to the first point along the wall's line where the wall is what the plan shows on top.
// The keeper is the wall of the lower ID, and IDs are random, so it is either wall.
const pickWall = async (page, id) => {
  const at = await box(page, id);
  const across = at.width >= at.height;
  const along = [0.25, 0.75, 0.4, 0.6].map((share) =>
    across ? [at.x + at.width * share, at.y + at.height / 2] : [at.x + at.width / 2, at.y + at.height * share],
  );
  const onIt = await page.evaluate(
    ([w, points]) => points.find(([x, y]) => document.elementFromPoint(x, y)?.closest('[data-id]')?.dataset.id === w),
    [id, along],
  );
  if (!onIt) throw new Error(`FAILED: no point along ${id} shows the wall itself`);
  await page.mouse.click(onIt[0], onIt[1]);
  await page.waitForSelector(`#pv-side [data-joins="${id}"] [data-joint]`);
};
await anna.keyboard.press('Escape');
await pickWall(anna, keeperWall);
check(
  (await anna.locator(`#pv-side select[data-joint="${otherWall}"]`).inputValue()) === 'mitre',
  `Anna's palette lists the joint with the other wall, a mitre as the rule makes it (the ${keeperWall === layeredId ? 'first' : 'corner'} wall keeps it)`,
);
await anna.locator(`#pv-side select[data-joint="${otherWall}"]`).selectOption('butt');
await bothHold(JSON.stringify({ first: keeperWall, kind: 'butt' }), 'Anna makes the joint a butt, and both pages hold it on the wall that keeps it');
const butted = await until(
  async () => await filledByServer(layeredId),
  (text) => text !== cornered,
  'the server works the butt',
);
await bothTake(layeredId, butted, "both pages take the server's filling of the first wall at the butt");
await bothTake(cornerId, await filledByServer(cornerId), 'and of the corner wall');
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', keeperWall);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), keeperWall);
pass('Anna lets go of the wall, and Ben sees it free');

await ben.keyboard.press('Escape');
await pickWall(ben, keeperWall);
check(
  (await ben.locator(`#pv-side select[data-joint="${otherWall}"]`).inputValue()) === 'butt',
  "Ben's palette shows the joint as Anna made it",
);
await ben.locator('#pv-side [data-wall-wrap] select[data-wrap="ends"]').selectOption('exterior');
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (w) => window.spare.elements.get(w)?.el.recipe.args.wrapping?.ends === 'exterior' && window.spare.elements.get(w)?.fill?.recipe?.args?.wrap?.ends === 'exterior',
    keeperWall,
  );
}
pass("Ben gives the wall its own wrapping at its ends, and both pages take it, filled by the server");
await ben.locator(`#pv-side [data-act="stackjointswitch"][data-joint="${otherWall}"]`).click();
await bothHold(JSON.stringify({ first: otherWall, kind: 'butt' }), 'Ben switches which wall runs through, and both pages hold it');
const switched = await until(
  async () => await filledByServer(layeredId),
  (text) => text !== butted,
  'the server works the switched butt',
);
await bothTake(layeredId, switched, "both pages take the first wall as the switched joint shapes it");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built at the chosen joints matches the server's`);
}
const freshJoins = await signIn('anna');
await freshJoins.waitForFunction((id) => window.spare.elements.get(id)?.fill, layeredId);
check(
  (await filledOnPage(freshJoins, layeredId)) === switched &&
    (await jointOn(freshJoins, [keeperWall, otherWall])) === JSON.stringify({ first: otherWall, kind: 'butt' }),
  'a fresh load holds the joint and the first wall as the server has them now',
);
await freshJoins.context().close();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), keeperWall);
pass('Ben lets go of the wall, and Anna sees it free');

const viewer = await signIn('anna', '**/shapes/**');
await viewer.waitForSelector('g.element[data-id="D-101"] .body');
check(await viewer.evaluate(() => window.spare.viewing), "a browser that can't build still draws the stored shapes");
await drag(viewer, 'D-101', 80, 0, 5);
await viewer.mouse.up();
check(
  (await viewer.evaluate(() => window.spare.pending.length)) === 0,
  'and sends no edits: it is a viewer',
);

console.log('\n   Workshop');
// Covers: app/tools/workshop/ demo/workshop/ crates/construct-workshop/ server/scripts/build-workshop.sh
await anna.click('#b-disc');
await anna.click('#disc-menu [data-a="workshop"]');
await anna.frameLocator('#sc-workshop iframe').locator('#engine[data-engine="kernel"]').waitFor({ timeout: 30000 });
const workshop = anna.frames().find((f) => f.url().endsWith('/workshop/'));
const built = await workshop.evaluate(() => document.querySelector('#vinfo').textContent);
console.log(`      ${built}`);
check(/^6 bodies, 87,549\.28 mm³\. 2 features wait for the kernel\./.test(built), 'Workshop opens, and the geometry kernel builds its sample part in the browser');
await shot(anna, 'anna-workshop');

// Workshop's parts are elements of the model, through the same edit log as walls and doors.
const openWorkshop = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="workshop"]');
  await page.frameLocator('#sc-workshop iframe').locator('#engine[data-engine="kernel"]').waitFor({ timeout: 30000 });
  return page.frames().find((f) => f.url().endsWith('/workshop/'));
};
const bracketWidth = (frame) =>
  frame.evaluate(() => window.WorkshopFrame.project().parts.find((p) => p.name === 'Bracket').params[0].value);
const storedWidth = (page) =>
  page.evaluate(() => {
    const part = window.spare.workshop.elements().find((e) => e.name === 'Bracket');
    return part ? part.recipe.args.params[0].value : null;
  });
const setWidth = async (frame, value) => {
  await frame.click('#left button.leaf:has-text("Bracket")');
  const field = frame.locator('#left input[data-chg="param"][data-a="0"]');
  await field.fill(String(value));
  await field.evaluate((el) => el.dispatchEvent(new Event('change', { bubbles: true })));
};
check(
  (await workshop.evaluate(() => window.WorkshopFrame.state().kept)) === 'sample',
  'a model with no parts shows the sample, kept nowhere until it is changed',
);
await setWidth(workshop, 150);
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.workshop.elements().length === 4);
check((await storedWidth(anna)) === 150, "the first change keeps the sample's three parts and its assembly in the model");
const benWorkshop = await openWorkshop(ben);
await ben.waitForFunction(() => window.spare.workshop.state().loaded);
check((await bracketWidth(benWorkshop)) === 150, "Ben's Workshop opens the parts Anna kept in the model");
await setWidth(workshop, 135.5);
await benWorkshop.waitForFunction(
  () => window.WorkshopFrame.project().parts.find((p) => p.name === 'Bracket').params[0].value === 135.5,
);
check((await storedWidth(ben)) === '135.5', 'and sees her next change live; a fraction is kept as decimal text');
await shot(ben, 'ben-workshop');
await anna.reload();
await anna.waitForSelector('#saved[data-state="live"]');
const again = await openWorkshop(anna);
await anna.waitForFunction(() => window.spare.workshop.state().loaded);
await again.waitForFunction(() => window.WorkshopFrame.state().kept === 'model');
check((await bracketWidth(again)) === 135.5, 'and after a reload the part comes back from the model');

console.log('\n   Grids, on the page');
// Covers: app/tools/architecture/grid.js crates/construct-grids/ crates/construct-api/src/cloud/grids.rs
//   crates/construct-regen/src/datum.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
// The seeded grids stand in the site setout, which the Arch model links as a shared package: both
// browsers draw them, seen and never picked. Ben then draws, undoes and redoes, renames, moves and
// deletes grids of the Arch model itself, and Anna's browser follows each step. Anna changes none of
// them, so no claim of Ben's is ever in her way.
const toArchitecture = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
};
await toArchitecture(anna);
await toArchitecture(ben);
const seededGrids = '#pv-canvas g.datum.linked[data-kind="grid"]';
const seededNames = (page) =>
  page.locator(seededGrids).evaluateAll((groups) => groups.map((g) => g.dataset.name).sort().join());
for (const page of [anna, ben]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 5, seededGrids);
}
check(
  (await seededNames(anna)) === '1,2,A,B,C' && (await seededNames(ben)) === '1,2,A,B,C',
  "the site setout's five grids are drawn in both browsers",
);
check(
  (await anna.locator(`${seededGrids}[data-name="A"] circle.bub`).count()) === 1 &&
    (await anna.locator(`${seededGrids}[data-name="A"] text.tn`).textContent()) === 'A',
  'each a chain line with its name in a bubble',
);
await shot(anna, 'anna-grids');

// A point of the model on a page's screen, through the plan's own drawing.
const onScreen = (page, x, y) =>
  page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = mx;
    point.y = my;
    const at = point.matrixTransform(svg.getScreenCTM());
    return [at.x, at.y];
  }, [x, y]);
const clickModel = async (page, x, y) => {
  const [sx, sy] = await onScreen(page, x, y);
  await page.mouse.click(sx, sy);
};
const ownGrids = '#pv-canvas g.datum.own[data-kind="grid"]';
const ownGrid = (name) => `${ownGrids}[data-name="${name}"]`;
const gridGroup = (id) => `#pv-canvas g.datum[data-datum="${id}"]`;
const gridName = '#pv-side input[data-key="datum-name"]';
const drawGrid = async (from, to) => {
  await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await ben.click('#ribbon [data-act="dtool"][data-a="architecture:grid"]');
  await clickModel(ben, ...from);
  await clickModel(ben, ...to);
  await ben.keyboard.press('Escape');
};
// Ben picks a grid by its bubble, the way a person does, after clicking off whatever he had.
const pickGrid = async (id) => {
  await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const bubble = await boxOf(ben.locator(`${gridGroup(id)} circle.bub`), `grid ${id}'s bubble`);
  await ben.mouse.click(bubble.x + bubble.width / 2, bubble.y + bubble.height / 2);
  await ben.waitForSelector(`${gridGroup(id)}[data-picked="yes"]`);
  await ben.waitForSelector(gridName);
};

// Left of the building, top to bottom, clear of the zoom buttons at the top right: the bubble
// goes at the top, where it starts.
await drawGrid([-1000, -1000], [-1000, 9000]);
await anna.waitForSelector(ownGrid('1'));
pass("Ben draws a grid with the grid tool, and Anna's browser draws it with the server's first name, 1");
const first = await anna.locator(ownGrid('1')).getAttribute('data-datum');
await ben.waitForSelector(ownGrid('1'));
check(
  (await ben.locator(ownGrid('1')).getAttribute('data-datum')) === first,
  'the same grid in both browsers',
);

await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'grid.create');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await anna.waitForFunction((at) => !document.querySelector(at), gridGroup(first));
pass("Ben's undo takes the grid away, and Anna's browser follows");
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
await anna.waitForSelector(`${gridGroup(first)}[data-name="1"]`);
pass('his redo puts it back, with its name, for her too');

await pickGrid(first);
await ben.locator(gridName).fill('A');
await ben.locator(gridName).press('Enter');
await anna.waitForSelector(`${gridGroup(first)}[data-name="A"]`);
pass("Ben renames it A in the properties palette, and Anna's browser shows the new name");
// Ben's page names the next grid after the one he last named, once the server's answer is in hand.
await ben.waitForSelector(`${gridGroup(first)}[data-name="A"]`);

// Along the bottom, left to right: the server names it after the grid Ben last named.
await drawGrid([0, 9800], [12000, 9800]);
await anna.waitForSelector(ownGrid('B'));
pass('his next grid is given the next name by the server, B, in both browsers');
const second = await anna.locator(ownGrid('B')).getAttribute('data-datum');

await pickGrid(second);
await ben.locator(gridName).fill('A');
await ben.locator(gridName).press('Enter');
const refusal = `#pv-side [data-problem="datum:${second}"]`;
await ben.waitForSelector(refusal);
const refused = await ben.locator(refusal).textContent();
check(
  refused.length > 0 && refused === (await ben.locator('#toast-m').textContent()),
  "a second grid named A is refused in the server's words, beside its name",
);
check((await anna.locator(`${gridGroup(second)}[data-name="B"]`).count()) === 1, 'and B keeps its name');

// A's far end, dragged by its handle from 9000 up to 8000.
await pickGrid(first);
const handle = await boxOf(ben.locator(`${gridGroup(first)} [data-grid-end="1"]`), "A's handle");
const [hx, hy] = [handle.x + handle.width / 2, handle.y + handle.height / 2];
const [tx, ty] = await onScreen(ben, -1000, 8000);
await ben.mouse.move(hx, hy);
await ben.mouse.down();
for (let i = 1; i <= 10; i += 1) {
  await ben.mouse.move(hx + ((tx - hx) * i) / 10, hy + ((ty - hy) * i) / 10);
  await ben.waitForTimeout(16);
}
await ben.mouse.up();
await anna.waitForFunction((at) => document.querySelector(at)?.dataset.y1 === '8000', gridGroup(first));
const ends = (page) => page.locator(gridGroup(first)).evaluate((g) => [g.dataset.x0, g.dataset.y0, g.dataset.x1, g.dataset.y1].join());
check((await ends(anna)) === '-1000,-1000,-1000,8000', "Ben drags A's end, and Anna's browser draws it where he left it");
await ben.waitForFunction((at) => document.querySelector(at)?.dataset.y1 === '8000', gridGroup(first));
check((await ends(ben)) === (await ends(anna)), "and Ben's shows the server's answer, the same");

await pickGrid(second);
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await ben.keyboard.press('Delete');
await anna.waitForFunction((at) => !document.querySelector(at), gridGroup(second));
pass("Ben deletes B with the Delete key, and it goes from Anna's browser");
check(
  (await anna.locator(ownGrids).count()) === 1 && (await anna.locator(seededGrids).count()) === 5,
  'A stays, and so do the seeded grids',
);
await shot(ben, 'ben-grids');

console.log('\n   Floors, from a boundary');
// Covers: app/tools/architecture/floor.js crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Anna draws an L-shaped floor with a hole, of a type she chooses in the floor tool's options, south
// of the building where nothing else is; Ben sees it, its hole drawn from its record. A boundary
// that crosses itself is turned back with the server's reason, beside the tool. Her undo and redo
// of the draw take it away and put it back. Then she picks it, reads its area in units, and lets go
// of it; only then does Ben pick it, read the same, and delete it, so the plan ends as it began.
const floorHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await floorHome(anna);
await floorHome(ben);
check((await asAnna('floor-types')).types.length === 0, 'the seed has no floor types yet');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor"]');
const floorTypeField = '#pv-side select[data-key="floor-type"]';
await anna.waitForSelector(`${floorTypeField} option[value="floor-concrete-150-screed-50"]`, { state: 'attached' });
const floorTypesMade = await asAnna('floor-types');
check(
  floorTypesMade.types.length === 3 && (await anna.locator(`${floorTypeField} option`).count()) === 3,
  'the floor tool has the server make its default floor types through the log, and offers them',
);
await anna.locator(floorTypeField).selectOption({ label: 'Concrete 150, 50 screed' });
await anna.waitForSelector('#pv-side [data-floor-layers="floor-concrete-150-screed-50"]');
check(
  (await anna.locator('#pv-side [data-floor-layers="floor-concrete-150-screed-50"] tr').count()) === 2,
  'Anna chooses Concrete 150, 50 screed, and the palette lists its two layers, top first',
);
// Corners in the model's millimetres, clicked where the plan draws them.
const floorClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
const floorEdge = [[7000, -2300], [10000, -2300], [10000, -1300], [8500, -1300], [8500, -500], [7000, -500]];
const floorHole = [[7500, -2000], [8000, -2000], [8000, -1600], [7500, -1600]];
await floorClicks(anna, [...floorEdge, floorEdge[0]]);
await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
await floorClicks(anna, [...floorHole, floorHole[0]]);
await anna.waitForFunction(() => /1 hole/.test(document.querySelector('#pv-side [data-floor-sketch="closed"]')?.textContent ?? ''));
pass('her edge closes on its first corner, and a hole inside it on its own');
await anna.keyboard.press('Enter');
const floorOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'floor')?.el.id;
await ben.waitForFunction(floorOf);
const floorId = await ben.evaluate(floorOf);
const floorDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] path.floor[data-holes="1"]`);
await ben.waitForFunction(floorDrawn, floorId);
pass("Anna's floor appears in Ben's browser, its hole drawn from its record");
const floorRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, floorId);
check(
  floorRecord.recipe.op === 'floor' &&
    floorRecord.recipe.args.layers.type === 'layers' &&
    floorRecord.props['@type'] === 'floor-concrete-150-screed-50' &&
    floorRecord.props['@level'] === '1',
  'its record reads its layers from the type she chose, its top tied to Level 1',
);
await shot(ben, 'ben-floor');

// A boundary that crosses itself: the server's reason, beside the tool, and the loop it turned back.
await floorClicks(anna, [[11000, -2300], [12500, -800], [12500, -2300], [11000, -800]]);
await anna.keyboard.press('Enter');
await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
await anna.keyboard.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="floor-draw"]');
const floorRefusal = await anna.locator('#pv-side [data-problem="floor-draw"]').textContent();
check(
  /'s boundary: the outer loop crosses or touches itself/.test(floorRefusal) &&
    floorRefusal === (await anna.locator('#toast-m').textContent()),
  "a boundary whose edges cross is turned back in the server's words, beside the floor tool",
);
await anna.waitForSelector('#pv-canvas [data-floor-refused]');
check(
  (await anna.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'floor').length)) === 1,
  'drawn where it was turned back, and no second floor made',
);
await shot(anna, 'anna-floor-refused');

await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), floorId);
pass("Anna's undo takes the floor she drew away, in Ben's browser too");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(floorDrawn, floorId);
await anna.waitForFunction(floorDrawn, floorId);
pass('and her redo puts it back, in both browsers');

// Its area and what else the server works out of it, in units, apart from what a person sets.
const floorInside = async (page) => onPlan(page, 9500, -1800);
const floorShown = await until(
  () => asAnna(`parameters/${floorId}`),
  (view) => view.parameters?.some((p) => p.id === 'floor.area' && p.from === 'read-only'),
  'the server works out the area of the floor',
);
const floorArea = floorShown.parameters.find((p) => p.id === 'floor.area').shown;
check(/^[0-9.]+ m²$/.test(floorArea), `the server gives its area in the document's units, ${floorArea}`);
const floorAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="floor.area"]')?.textContent === shown;
const floorAtAnna = await floorInside(anna);
await anna.mouse.click(floorAtAnna.x, floorAtAnna.y);
await anna.waitForFunction(floorAreaIs, floorArea);
check(
  (await anna.locator('#pv-side [data-read-only-rows] input').count()) === 0 &&
    (await anna.locator('#pv-side [data-floor-offset]').textContent()) === '0 mm',
  "Anna's palette shows it read-only, apart from the floor's type, level and offset",
);
await shot(anna, 'anna-floor-area');
// Picking it claimed it for her, as her redo had: Ben waits until she lets go.
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', floorId);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), floorId);
pass('Anna lets go of the floor, and Ben sees it free');
const floorAtBen = await floorInside(ben);
await ben.mouse.click(floorAtBen.x, floorAtBen.y);
await ben.waitForFunction(floorAreaIs, floorArea);
pass('Ben picks it and reads the same area in his palette');
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), floorId);
pass("Ben deletes it, and it is gone from Anna's plan");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the floor's included, matches the server's`);
}

console.log('\n   Views, in the project browser');
// Covers: app/tools/project/views.js crates/construct-views/ crates/construct-api/src/cloud/views.rs
//   server/src/plan.rs crates/construct-drawing/ crates/construct-styles/ app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Anna opens Level 1's plan from the browser's list of the model's views and the server draws it;
// Ben draws a wall, and the open plan shows it; Anna makes a plan view and renames it, and Ben's
// list follows each step; a fresh load agrees. A server on the geometry kernel draws the plan (the
// stand-in's has no cut), so a server without it says so in the plan pane instead, in its words.
const withKernel = process.env.STACK_GEOMETRY === 'kernel';
const viewLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
await toArchitecture(anna);
await toArchitecture(ben);
await ben.click('#browser [data-act="view"][data-a="l1"]');
await anna.waitForSelector(viewLeaf('Level 1 plan'));
await ben.waitForSelector(viewLeaf('Level 1 plan'));
check(
  (await anna.locator('#browser [data-act="stackview"]').allTextContents()).join('|').includes('Level 2 plan'),
  "the browser lists the model's views, one plan for each level",
);
await anna.click(viewLeaf('Level 1 plan'));
if (withKernel) {
  await anna.waitForSelector('#pv-canvas g.drawn path[data-material]', { state: 'attached' });
  await anna.waitForSelector('#pv-canvas g.drawn line[data-element="W-101"]', { state: 'attached' });
  check(
    (await anna.locator('#pv-canvas g.drawn line[data-role]').count()) > 8,
    "Anna opens Level 1's plan and the server's drawing shows cut lines and hatches",
  );
} else {
  await anna.waitForSelector('#pv-canvas .stack-plan-note.bad');
  check(
    /without the geometry kernel/.test(await anna.locator('#pv-canvas .stack-plan-note').textContent()),
    'a server without the kernel says in the plan pane that it cannot draw the plan',
  );
}
await shot(anna, 'anna-open-view');

// Ben draws a wall on Level 1 at a place nothing stands; it appears in Anna's open plan.
const wallsOf = (page) =>
  page.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered').map((p) => p.el.id));
const wallsBefore = await wallsOf(ben);
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
const viewWallStart = await onPlan(ben, 2000, 10000);
const viewWallEnd = await onPlan(ben, 4500, 10000);
await ben.mouse.click(viewWallStart.x, viewWallStart.y);
await ben.mouse.click(viewWallEnd.x, viewWallEnd.y);
await ben.keyboard.press('Escape');
const viewsNewWall = async (page) => {
  for (let tries = 0; tries < 100; tries += 1) {
    const found = (await wallsOf(page)).find((id) => !wallsBefore.includes(id));
    if (found) return found;
    await page.waitForTimeout(100);
  }
  throw new Error("FAILED: Ben's new wall never reached the page");
};
const viewWallId = await viewsNewWall(anna);
if (withKernel) {
  await anna.waitForSelector(`#pv-canvas g.drawn line[data-element="${viewWallId}"]`, { state: 'attached' });
  pass("Ben draws a wall and Anna's open plan shows it, as the server draws it");
} else {
  pass("Ben draws a wall and it reaches Anna's plan");
}
await shot(anna, 'anna-view-with-ben-wall');

// Anna makes a plan view; Ben's list shows it.
await anna.locator('#browser [data-key="new-view-name"]').fill('Ground floor plan');
await anna.locator('#browser [data-act="stacknewview"]').click();
await ben.waitForSelector(viewLeaf('Ground floor plan')).catch(async (error) => {
  const said = await anna.locator('#browser').innerText();
  throw new Error(`${error.message}
Anna's browser: ${said}
views: ${JSON.stringify(await ben.evaluate(() => window.spare.views))}`);
});
await anna.waitForSelector(viewLeaf('Ground floor plan'));
pass("Anna makes a plan view in the browser and Ben's list shows it");
const madeView = await ben.evaluate(() => window.spare.views.find((v) => v.name === 'Ground floor plan'));
check(madeView.kind === 'floor_plan' && madeView.level === '1', 'a floor plan of Level 1, made by the view command');

// Anna opens it and renames it by typing the new name and pressing Enter.
await anna.click(viewLeaf('Ground floor plan'));
const renameField = `#browser input[data-key="view-name:${madeView.id}"]`;
await anna.waitForSelector(renameField);
await anna.locator(renameField).fill('Level 1 working plan');
await anna.locator(renameField).press('Enter');
await ben.waitForSelector(viewLeaf('Level 1 working plan'));
await anna.waitForSelector(viewLeaf('Level 1 working plan'));
check(
  (await ben.locator(viewLeaf('Ground floor plan')).count()) === 0,
  "Anna renames it and Ben sees the new name, not the old",
);

// A fresh load agrees with both.
const fresh = await signIn('anna');
await fresh.waitForSelector(viewLeaf('Level 1 working plan'));
const freshNames = await fresh.evaluate((url) => fetch(url).then((r) => r.json()).then((list) => list.map((v) => v.name)), `${model}/views`);
check(
  freshNames.join('|') === 'Level 1 plan|Level 1 working plan|Level 2 plan',
  'a fresh load lists the same views, by name',
);
await fresh.context().close();
console.log('\n   Dimensions, between two walls');
// Covers: app/tools/architecture/dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/project/views.js crates/construct-views/ crates/construct-api/src/cloud/views.rs
//   server/src/plan.rs crates/construct-drawing/ crates/construct-styles/ app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Both people have Level 1's working plan open: a dimension belongs to one view. Anna draws two
// vertical walls south of the building and dimensions them with the dimension tool, picking each
// wall at the side she means and then the place for the line; both browsers draw the line, its
// witness lines and the value the server worked out. She drags the line and Ben sees it move. Ben
// drags one wall and both browsers show the new value. Ben deletes that wall: both show the warning,
// naming it, and no value; his undo puts the wall back and the value with it. Anna deletes the
// dimension, and the walls go.
const dimView = madeView.id;
for (const page of [anna, ben]) {
  await page.click(viewLeaf('Level 1 working plan'));
}
const dimLines = '#pv-canvas g.dim[data-kind="dimension"]';
const dimText = `${dimLines} text.dimt[data-segment]`;
const dimListing = async () => (await asAnna(`views/${dimView}/dimensions`)).dimensions;
const dimWallsBefore = await wallsOf(anna);
// Anna's two walls are the ones her page's two wall.draw edits name. Her page's socket is listened
// to from here: each wall.draw it sends is noted, with what the server says of it (its
// acknowledgement, or the words it turned it back with) and the entry it comes back as. A wait for
// "two walls her page did not hold before" timed out once on a fast runner and said nothing of why
// (#1530): this one waits for the walls her edits made, and a wait that times out says where each
// stands. Of the walls her page did not hold before, each page must then hold her two and no other.
await anna.evaluate(() => {
  const draws = new Map();
  const sockets = [];
  const hear = (event) => {
    const message = JSON.parse(event.data);
    const draw = draws.get(message.t === 'entry' ? message.entry.counter : message.counter);
    if (!draw || (message.t === 'entry' && message.entry.client !== window.spare.client)) return;
    if (message.t === 'ack') draw.ack = message.seq;
    else if (message.t === 'rejected') draw.refused = message.reason;
    else if (message.t === 'entry') {
      draw.entry = message.entry.seq;
      if (message.entry.failed) draw.refused = message.entry.failed;
      draw.record = message.entry.changes.find((change) => change.piece === draw.element)?.after;
    }
  };
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'wall.draw') {
      const draw = draws.get(message.counter) ?? { counter: message.counter, element: message.args.element, sent: 0 };
      draw.sent += 1;
      draws.set(message.counter, draw);
    }
    if (!sockets.includes(this)) {
      sockets.push(this);
      this.addEventListener('message', hear);
    }
    return send.call(this, data);
  };
  window.dimDraws = {
    draws,
    done: () => {
      WebSocket.prototype.send = send;
      for (const socket of sockets) socket.removeEventListener('message', hear);
    },
  };
});
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
// Each point is clicked on the plan itself, so the click waits until nothing else is over it. For
// 3.8 s after the floors section turns Anna's crossing boundary back, its notice is over the plan's
// lower middle with a "Send a report" button that takes clicks. On a fast run the second wall's end
// landed on that button, never reached the plan, and the wall was never drawn (#1530).
const onThePlan = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  const plan = page.locator('#pv-canvas');
  const box = await plan.boundingBox();
  await plan.click({ position: { x: at.x - box.x, y: at.y - box.y } });
};
for (const x of [7000, 11000]) {
  await onThePlan(anna, x, 8700);
  await onThePlan(anna, x, 10100);
}
await anna.keyboard.press('Escape');
// Where each of Anna's walls stands on a page whose wait timed out. On her page: each wall.draw
// edit it made, whether it was sent (one made while the page was not connected waits in
// window.spare.pending and never reaches the socket), what the server said of it (the
// acknowledgement of a resend carries the page's latest seq, not the edit's own) and the entry it
// came back as. On either page: whether it holds the wall, filled with its layers, what it asked
// the server for of it (window.spare.asking keeps each answer's status once it has come, so an ask
// still on its way is "not answered"), and any other wall it holds that was not there before.
const dimStanding = ({ ids, before }) => {
  const said = (what, path) => {
    const answers = window.spare.asking.filter((asked) => asked.path === path).map((asked) => asked.status);
    return answers.length ? `${what} answered ${answers.join(', ')}` : `${what} not answered`;
  };
  const filled = (piece) =>
    piece.fill?.recipe?.args?.layers ? 'filled with layers' : `not filled with layers${piece.fill?.failed ? ` (${piece.fill.failed.code}: ${piece.fill.failed.message})` : ''}`;
  const mine = Boolean(window.dimDraws);
  const draws = mine ? [...window.dimDraws.draws.values()] : ids.map((element) => ({ element }));
  if (mine) {
    for (const edit of window.spare.pending) {
      if (edit.cmd === 'wall.draw' && !window.dimDraws.draws.has(edit.counter)) draws.push({ counter: edit.counter, element: edit.args.element, sent: 0 });
    }
  }
  const words = draws.map((draw) => {
    const parts = [];
    if (mine) {
      parts.push(draw.sent === 0 ? 'not sent' : draw.sent > 1 ? `sent ${draw.sent} times` : 'sent');
      if (window.spare.pending.some((edit) => edit.counter === draw.counter)) parts.push('still pending on the page');
      if (draw.sent) parts.push(draw.ack ? (draw.sent > 1 ? `acknowledged (latest seq ${draw.ack})` : `acknowledged as #${draw.ack}`) : 'not acknowledged');
      if (draw.refused) parts.push(`turned back: ${draw.refused}`);
      else if (draw.entry) parts.push(`its entry #${draw.entry} came`, said('its record', `record/${draw.record}`));
      else if (draw.sent) parts.push('no entry came');
    }
    const piece = window.spare.elements.get(draw.element);
    parts.push(piece ? 'held on the page' : 'not held on the page', said('its filling', `filled/${draw.element}`));
    if (piece) parts.push(filled(piece));
    return `${draw.element}: ${parts.join(', ')}`;
  });
  const others = [...window.spare.elements.values()]
    .filter((piece) => piece.el.recipe.op === 'wall.layered' && !before.includes(piece.el.id) && !draws.some((draw) => draw.element === piece.el.id))
    .map((piece) => `${piece.el.id} (${filled(piece)})`);
  const whose = mine ? `Anna's page made ${draws.length} wall.draw ${draws.length === 1 ? 'edit' : 'edits'}` : "Ben's page";
  const held = others.length ? `. Other walls it holds that were not there before: ${others.join(', ')}` : '';
  return `${words.length ? `${whose}: ${words.join('; ')}` : whose}${held}`;
};
const dimWhereNot = 'where the walls stand could not be read';
await anna
  .waitForFunction(() => {
    const ids = new Set([...window.dimDraws.draws.values()].map((draw) => draw.element));
    return ids.size === 2 && [...ids].every((id) => window.spare.elements.get(id)?.el.recipe.op === 'wall.layered' && Boolean(window.spare.elements.get(id).fill?.recipe?.args?.layers));
  })
  .catch(async (error) => {
    const standing = await anna.evaluate(dimStanding, { ids: [], before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: Anna's page does not hold her two walls, filled with their layers (${error.message.split('\n')[0]}). ${standing}`);
  });
const dimIds = await anna.evaluate(() => [...new Set([...window.dimDraws.draws.values()].map((draw) => draw.element))]);
await ben
  .waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.el.recipe.op === 'wall.layered' && Boolean(window.spare.elements.get(id).fill?.recipe?.args?.layers)), dimIds)
  .catch(async (error) => {
    const standing = await ben.evaluate(dimStanding, { ids: dimIds, before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: Ben's page does not hold Anna's two walls, filled with their layers (${error.message.split('\n')[0]}). ${standing}`);
  });
await anna.evaluate(() => window.dimDraws.done());
// Of the walls Anna's page did not hold before, each page holds her two and no other: a wall that
// came to a page late, or one more drawn, is named here (the wait for "two new walls" it replaces
// timed out on one).
for (const [page, whose] of [
  [anna, "Anna's page"],
  [ben, "Ben's page"],
]) {
  const others = await page.evaluate(
    ({ ids, before }) =>
      [...window.spare.elements.values()].filter((piece) => piece.el.recipe.op === 'wall.layered' && !before.includes(piece.el.id) && !ids.includes(piece.el.id)).map((piece) => piece.el.id),
    { ids: dimIds, before: dimWallsBefore },
  );
  if (others.length) {
    const standing = await page.evaluate(dimStanding, { ids: dimIds, before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: ${whose} holds, besides Anna's two walls, ${others.length === 1 ? 'a wall' : 'walls'} it did not hold before: ${others.join(', ')}. ${standing}`);
  }
}
const [dimWallA, dimWallB] = (
  await anna.evaluate((ids) => ids.map((id) => [id, Number(window.spare.elements.get(id).el.recipe.args.start[0].split(':').pop()) / 6400]), dimIds)
)
  .sort((a, b) => a[1] - b[1])
  .map((found) => found[0]);
pass("Anna draws two vertical walls, 4000 mm apart, and both browsers have them");

// The tool: picking a wall by the side nearer the click; the palette lists what is picked.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:dim"]').first().click();
await anna.waitForSelector('#pv-side select[data-key="dim-layout"]');
check((await anna.locator('#pv-side select[data-key="dim-layout"]').inputValue()) === 'horizontal', 'the dimension tool offers a horizontal dimension to begin with');
const pickAt = async (page, id, fraction) => {
  const found = await box(page, id);
  await page.mouse.click(found.x + found.width * fraction, found.y + found.height / 2);
};
await pickAt(anna, dimWallA, 0.85);
await anna.waitForSelector('#pv-canvas g.dim-pick[data-pick="0"]');
await pickAt(anna, dimWallB, 0.15);
await anna.waitForSelector('#pv-canvas g.dim-pick[data-pick="1"]');
const picked = await anna.locator('#pv-side [data-dim-picks] li').allTextContents();
check(
  picked.length === 2 && picked[0].includes(dimWallA) && picked[1].includes(dimWallB) && picked.every((words) => /face of/.test(words)),
  "Anna picks the near side of each wall, and the palette says which faces she has picked",
);
await clickModel(anna, 9000, 8350);
await anna.waitForSelector(dimLines);
await ben.waitForSelector(dimLines);
const dimId = await anna.locator(dimLines).getAttribute('data-dim');
check((await ben.locator(dimLines).getAttribute('data-dim')) === dimId, "Anna's dimension is the same one in Ben's browser");
const dimValue = (page) => page.locator(dimText).first().textContent();
await anna.waitForFunction((at) => document.querySelector(at)?.textContent, dimText);
await ben.waitForFunction((at) => document.querySelector(at)?.textContent, dimText);
const dimListed = await dimListing();
check(
  dimListed.length === 1 && dimListed[0].segments.length === 1 && dimListed[0].references.length === 2,
  "the server lists one dimension with one segment between two references",
);
check(
  (await dimValue(anna)) === dimListed[0].segments[0].text && (await dimValue(ben)) === dimListed[0].segments[0].text,
  "both browsers show the value the server worked out: the page works out nothing",
);
const dimFirst = await dimValue(anna);
// The walls' lines are 4000 mm apart; a near face is half a wall's thickness off its line, so the clear distance is a little less.
const dimBase = parseFloat(dimFirst);
check(dimFirst === `${dimBase} mm` && dimBase > 3500 && dimBase < 4000, `the distance between the picked faces of walls 4000 mm apart, less their thickness (${dimFirst})`);
check(
  (await anna.locator(`${dimLines} line.dim-w`).count()) === 2 && (await anna.locator(`${dimLines} line.dim-tick`).count()) === 2,
  'drawn with a witness line and a tick at each wall',
);
await shot(anna, 'anna-dimension');

// Anna lets go of the tool, picks the dimension by its line and drags the line up; Ben sees it move.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => document.querySelector('#pv-canvas svg') && !document.querySelector('#pv-side select[data-key="dim-layout"]'));
check((await ben.locator(dimLines).getAttribute('data-line')) === '8350', "the line is at 8350 in Ben's browser");
// A line has no height for the browser to find: it is picked where the model puts it.
const [lineX, lineY] = await onScreen(anna, 9000, 8350);
const [liftX, liftY] = await onScreen(anna, 9000, 8150);
await anna.mouse.move(lineX, lineY);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) {
  await anna.mouse.move(lineX + ((liftX - lineX) * i) / 10, lineY + ((liftY - lineY) * i) / 10);
  await anna.waitForTimeout(16);
}
await anna.mouse.up();
await ben.waitForFunction((at) => document.querySelector(at)?.dataset.line === '8150', dimLines);
await anna.waitForFunction((at) => document.querySelector(at)?.dataset.line === '8150', dimLines);
check((await dimValue(ben)) === dimFirst, "Anna drags the dimension's line, and Ben's browser draws it there, its value unchanged");
check((await dimListing())[0].layout.y === `length:q0:${8150 * 6400}`, 'and the server stores the line at 8150');
await anna.waitForSelector(`${dimLines}[data-picked="yes"]`);
check((await anna.locator('#pv-side [data-dim-segment="0"]').textContent()) === dimFirst, "the palette reads the same value");

// Ben drags the second wall to the right; both show the new value.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
const wallBefore = await position(ben, dimWallB);
await drag(ben, dimWallB, 40, 0);
await ben.mouse.up();
await ben.waitForFunction(([id, x]) => Number(document.querySelector(`g.element[data-id="${id}"]`)?.dataset.x) !== x, [dimWallB, wallBefore[0]]);
await ben.waitForFunction(() => window.spare.pending.length === 0);
const wallAfter = await position(ben, dimWallB);
const shift = wallAfter[0] - wallBefore[0];
check(shift > 0, "Ben drags the right-hand wall to the right");
const widerValue = `${dimBase + shift} mm`;
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [dimText, widerValue]);
}
check((await dimListing())[0].segments[0].text === widerValue, `both browsers show ${widerValue}, the server's new value, and not a number worked out on the page`);

// Ben deletes the wall: the dimension keeps its other reference and says what is wrong.
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await ben.keyboard.press('Delete');
for (const page of [anna, ben]) {
  await page.waitForFunction((at) => Number(document.querySelector(at)?.dataset.warnings) > 0, dimLines);
  await page.waitForFunction((at) => !document.querySelector(at), dimText);
}
pass("Ben deletes the wall; both browsers draw the dimension with no value and a mark for its warning");
await anna.waitForSelector('#pv-side [data-dim-warnings] li');
check(
  (await anna.locator('#pv-side [data-dim-warnings] li').first().textContent()).includes(dimWallB),
  "Anna's palette names the wall that is gone, in the server's words",
);
await ben.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [dimText, widerValue]);
  await page.waitForFunction((at) => Number(document.querySelector(at)?.dataset.warnings) === 0, dimLines);
}
pass("Ben's undo puts the wall back, and both browsers show the value again with no warning");

// Anna deletes the dimension with the Delete key; then the walls go, each by the person holding it.
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
for (const page of [anna, ben]) await page.waitForFunction((at) => !document.querySelector(at), dimLines);
pass("Anna deletes the dimension with the Delete key and it goes from Ben's browser too");
check((await dimListing()).length === 0, 'and the server lists none');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await pickAt(ben, dimWallB, 0.5);
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await pickAt(anna, dimWallA, 0.5);
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), dimWallA);
await ben.click('#browser [data-act="view"][data-a="l1"]');
pass('both walls are deleted, and the plan is as it was before the dimension');
console.log('\n   Dimensions: angles, an aligned dimension and equal segments');
// Covers: app/tools/architecture/dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/architecture/grid.js crates/construct-grids/ crates/construct-api/src/cloud/grids.rs
//   crates/construct-regen/src/datum.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Both people have Level 1's working plan open. Anna draws grid lines south of the building, above the view bar (the
// wall tool draws along x or y; a grid goes any way): one running east, one at 3:4 off it, one
// square to that (a 3:4:5 corner, off the axes) and one parallel to the 3:4 grid, 500 mm across
// it. With the dimension tool she measures the angle between the first two (36.87°, the nearest
// unit, not exact) and the corner (90.00°, exact), each by picking the two grids and clicking
// inside the angle she means, and the aligned distance across the parallel pair (500 mm). Ben's
// browser draws each as the server worked it out, and Ben reads the angle in his palette. Then she
// draws four walls across a run and dimensions them as a string; Ben is working on one of them when
// she makes the segments equal, and the server says so by name; once he lets go she makes them
// equal, the walls move in one step and both browsers show three equal segments; her undo puts
// every wall back. Each thing is drawn after the last one is there, as a person draws.
for (const page of [anna, ben]) {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await page.click(viewLeaf('Level 1 working plan'));
}
await anna.waitForSelector('#pv-canvas svg');
await ben.waitForSelector('#pv-canvas svg');
// A click on the plan where a person would click: once nothing covers that spot (a note, a
// toast, the edge of the window), and if something does, it is said what.
const clickPlan = async (page, x, y) => {
  const [sx, sy] = await onScreen(page, x, y);
  await page
    .waitForFunction(([px, py]) => document.elementFromPoint(px, py)?.closest('#pv-canvas svg'), [sx, sy])
    .catch(async (error) => {
      const over = await page.evaluate(([px, py]) => {
        const e = document.elementFromPoint(px, py);
        return e ? `${e.tagName} ${e.id} ${e.getAttribute('class')} ${e.textContent?.slice(0, 80)}` : `nothing (the window is ${innerWidth} by ${innerHeight})`;
      }, [sx, sy]);
      console.log(`   (${x}, ${y}) in ${page === anna ? 'Anna' : 'Ben'}'s plan, at ${Math.round(sx)}, ${Math.round(sy)} on screen, is under ${over}`);
      throw error;
    });
  await page.mouse.click(sx, sy);
};
const angText = (id) => `#pv-canvas g.dim[data-dim="${id}"] text.dimt[data-segment]`;
const ownGridIds = (page) => page.locator(ownGrids).evaluateAll((gs) => gs.map((g) => g.dataset.datum));
// Anna draws a grid from one point to another; both browsers have it before she draws the next.
const angGrid = async (from, to) => {
  const before = await ownGridIds(anna);
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:grid"]');
  await anna.waitForSelector('#pv-canvas svg');
  await clickPlan(anna, ...from);
  await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.includes('other end'));
  await clickPlan(anna, ...to);
  await anna.waitForFunction(() => !document.querySelector('#hint')?.textContent.includes('other end'));
  for (const page of [anna, ben]) {
    await page
      .waitForFunction(
        ([at, seen]) => [...document.querySelectorAll(at)].some((g) => !seen.includes(g.dataset.datum)),
        [ownGrids, before],
      )
      .catch(async (error) => {
        // Say what the page had in hand, so a miss is read to its cause.
        const state = await page.evaluate(() => ({
          hint: document.querySelector('#hint')?.textContent,
          problems: [...window.spare.problems.entries()],
          pending: window.spare.pending.length,
          view: window.spare.openView,
        }));
        console.log(`   the grid from ${from} to ${to} is not drawn in ${page === anna ? 'Anna' : 'Ben'}'s browser: ${JSON.stringify(state)}`);
        throw error;
      });
  }
  await anna.keyboard.press('Escape');
  return (await ownGridIds(anna)).find((id) => !before.includes(id));
};
// East; 3:4 off it; square to that; parallel to the 3:4 grid, 500 mm across.
const angGrids = [];
for (const [from, to] of [
  [[7000, 8500], [9400, 8500]],
  [[7400, 8800], [8600, 9700]],
  [[9600, 8800], [9000, 9600]],
  [[7100, 9200], [8300, 10100]],
]) {
  angGrids.push(await angGrid(from, to));
}
check(
  (await anna.locator(gridGroup(angGrids[1])).getAttribute('data-x1')) === '8600' &&
    (await ben.locator(gridGroup(angGrids[3])).getAttribute('data-y1')) === '10100',
  'Anna draws four grids, one east, one at 3:4, one square to it and one parallel to it, and both browsers have them where she drew them',
);
// Anna draws walls, one at a time: each is there before she draws the next.
const newLayered = (before) =>
  [...window.spare.elements.values()]
    .filter((p) => p.el.recipe.op === 'wall.layered' && !before.includes(p.el.id) && p.fill?.recipe?.args?.layers)
    .map((p) => [p.el.id, p.el.recipe.args.start.map((v) => Number(v.split(':').pop()) / 6400)]);
const drawWalls = async (page, walls) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await page.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
  const before = await wallsOf(page);
  for (const [n, [x0, y0, x1, y1]] of walls.entries()) {
    await page.waitForSelector('#pv-canvas svg');
    await clickPlan(page, x0, y0);
    await page.waitForFunction(() => document.querySelector('#hint')?.textContent.includes('end point'));
    await clickPlan(page, x1, y1);
    await page.waitForFunction(
      ([seen, count]) => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered' && !seen.includes(p.el.id)).length === count,
      [before, n + 1],
    );
  }
  await page.keyboard.press('Escape');
};
const bothHave = async (before, count) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(
      ([seen, n]) => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered' && !seen.includes(p.el.id) && p.fill?.recipe?.args?.layers).length === n,
      [before, count],
    );
  }
};

// The tool offers every kind; an angle is two grids and a click inside the angle meant.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:dim"]').first().click();
const kindSelect = '#pv-side select[data-key="dim-layout"]';
await anna.waitForSelector(kindSelect);
const kinds = await anna.locator(`${kindSelect} option`).evaluateAll((options) => options.map((o) => o.value));
check(
  ['horizontal', 'vertical', 'aligned', 'ordinate-x', 'ordinate-y', 'angular', 'radial', 'diameter', 'arc_length'].every((k) => kinds.includes(k)),
  'the dimension tool offers linear, aligned, ordinate, angle, radius, diameter and arc length dimensions',
);
const makeDimension = async (kind, picks, place) => {
  await anna.locator(kindSelect).selectOption(kind);
  await anna.waitForFunction(([at, k]) => document.querySelector(at)?.value === k, [kindSelect, kind]);
  for (const [i, [x, y]] of picks.entries()) {
    await clickPlan(anna, x, y);
    await anna.waitForSelector(`#pv-canvas g.dim-pick[data-pick="${i}"]`);
  }
  const before = (await dimListing()).map((d) => d.id);
  await clickPlan(anna, place[0], place[1]);
  await anna.waitForFunction(
    ([at, seen]) => [...document.querySelectorAll(at)].some((g) => !seen.includes(g.dataset.dim)),
    ['#pv-canvas g.dim[data-kind="dimension"]', before],
  );
  const made = (await dimListing()).find((d) => !before.includes(d.id));
  return made;
};
const acute = await makeDimension('angular', [[8200, 8500], [8000, 9250]], [8000, 8750]);
check(acute.kind === 'angular' && acute.figure.kind === 'arc', 'Anna picks the east grid and the 3:4 grid and clicks inside the angle: the server makes an angle drawn as an arc');
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(acute.id), '36.87°']);
}
check(
  acute.segments[0].angle === 'angle:331829079' && acute.segments[0].exact === false,
  'both browsers show 36.87°: the nearest unit to 36.8699°, marked not exact',
);
check((await ben.locator(`#pv-canvas g.dim[data-dim="${acute.id}"] path.dim-arc`).count()) === 1, "and Ben's browser draws its arc");
const corner = await makeDimension('angular', [[8000, 9250], [9300, 9200]], [8500, 9400]);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(corner.id), '90.00°']);
}
check(corner.segments[0].exact === true, 'the 3:4:5 corner off the axes is exactly 90.00° in both browsers');
const across = await makeDimension('aligned', [[8000, 9250], [7700, 9650]], [7850, 9450]);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(across.id), '500 mm']);
}
check(across.layout.kind === 'aligned' && across.segments[0].exact, 'an aligned dimension across the parallel grids reads 500 mm, exactly, in both browsers');
await shot(anna, 'anna-angles');
await shot(ben, 'ben-angles');

// Ben picks the angle: his palette reads it as the server words it.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const [arcX, arcY] = await ben.evaluate((id) => {
  const d = window.spare.dimensions.list.find((x) => x.id === id);
  return [Number(d.figure.middle.x.split(':').pop()) / 6400, Number(d.figure.middle.y.split(':').pop()) / 6400];
}, acute.id);
await clickPlan(ben, arcX, arcY);
await ben.waitForSelector(`#pv-canvas g.dim[data-dim="${acute.id}"][data-picked="yes"]`);
check((await ben.locator('#pv-side [data-dim-kind]').textContent()) === 'Angle', "Ben picks the angle by its arc and his palette says it is an angle");
check((await ben.locator('#pv-side [data-dim-segment="0"]').textContent()) === '36.87°', 'with its value');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A string across four walls, made equal.
await anna.keyboard.press('Escape');
const eqWallsBefore = await wallsOf(anna);
await drawWalls(anna, [
  [11000, 8500, 11000, 9700],
  [11600, 8500, 11600, 9700],
  [13500, 8500, 13500, 9700],
  [14000, 8500, 14000, 9700],
]);
await bothHave(eqWallsBefore, 4);
const eqWalls = (await anna.evaluate(newLayered, eqWallsBefore)).sort((a, b) => a[1][0] - b[1][0]).map((w) => w[0]);
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:dim"]').first().click();
await anna.waitForSelector(kindSelect);
const eqRun = await makeDimension('horizontal', [[11000, 9100], [11600, 9100], [13500, 9100], [14000, 9100]], [12500, 10000]);
const runTexts = (page) => page.locator(`#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`).allTextContents();
for (const page of [anna, ben]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`);
}
check(JSON.stringify(await runTexts(ben)) === JSON.stringify(['600 mm', '1900 mm', '500 mm']), 'Anna dimensions the four walls as a string: 600, 1900 and 500 mm in both browsers');

// Anna lets go of the third wall; Ben takes it.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !document.querySelector('#pv-side select[data-key="dim-layout"]'));
await clickPlan(anna, 13500, 9100);
await anna.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`) && window.spare.claims?.get?.(id)?.person, eqWalls[2]);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims?.get?.(id), eqWalls[2]);
await ben.waitForFunction((id) => !window.spare.claims?.get?.(id), eqWalls[2]);
await clickPlan(ben, 13500, 9100);
await anna.waitForSelector(`g.element[data-id="${eqWalls[2]}"] text.claimt`);
pass('Anna lets go of the third wall and Ben takes it: Anna sees him working on it');

// Anna picks the string and makes its segments equal: the server names the wall in Ben's hands.
await clickPlan(anna, 12500, 10000);
await anna.waitForSelector(`#pv-canvas g.dim[data-dim="${eqRun.id}"][data-picked="yes"]`);
await anna.click('#pv-side [data-act="stackdimequal"]');
const eqRefusal = `#pv-side [data-problem="dim:${eqRun.id}"]`;
await anna.waitForSelector(eqRefusal);
const refusedWords = await anna.locator(eqRefusal).textContent();
check(
  refusedWords.includes(`Reference 3 (the reference line of ${eqWalls[2]}) cannot move`) && refusedWords.includes('Ben is working on it'),
  `Anna's "make the segments equal" is turned back, naming the wall Ben is working on (${refusedWords})`,
);
check(JSON.stringify(await runTexts(ben)) === JSON.stringify(['600 mm', '1900 mm', '500 mm']), 'and nothing moved');

// Ben lets go; Anna makes them equal; both see three equal segments and the walls where they went.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"] text.claimt`), eqWalls[2]);
await anna.click('#pv-side [data-act="stackdimequal"]');
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (at) => [...document.querySelectorAll(at)].map((t) => t.textContent).join('|') === '1000 mm|1000 mm|1000 mm',
    `#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`,
  );
}
await ben.waitForFunction(
  ([a, b]) => [a, b].map((w) => Number(window.spare.elements.get(w).el.recipe.args.start[0].split(':').pop()) / 6400).join() === '12000,13000',
  [eqWalls[1], eqWalls[2]],
);
pass("Ben lets go and Anna makes the segments equal: in Ben's browser the inner walls are at 12000 and 13000");
const equalNow = (await dimListing()).find((d) => d.id === eqRun.id);
check(equalNow.equalities[0]?.holds === true && equalNow.equalities[0]?.equal === true, 'the server holds the three segments equal, exactly');
await anna.waitForSelector('#pv-side [data-dim-equal]');
check((await anna.locator('#pv-side [data-dim-equal]').textContent()).endsWith(': equal'), "Anna's palette says they are equal");
await shot(ben, 'ben-equal');

// One step: Anna's undo puts both walls back and the equality goes.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'dimension.equalize');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (at) => [...document.querySelectorAll(at)].map((t) => t.textContent).join('|') === '600 mm|1900 mm|500 mm',
    `#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`,
  );
}
await ben.waitForFunction(
  ([a, b]) => [a, b].map((w) => Number(window.spare.elements.get(w).el.recipe.args.start[0].split(':').pop()) / 6400).join() === '11600,13500',
  [eqWalls[1], eqWalls[2]],
);
pass("Anna's undo puts both walls back in one step, in Ben's browser too");

// Anna deletes what she made: the four dimensions, then the eight walls.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
for (const made of [eqRun, acute, corner, across]) {
  const [mx, my] = await anna.evaluate((id) => {
    const d = window.spare.dimensions.list.find((x) => x.id === id);
    const at = d.figure.kind === 'arc' ? d.figure.middle : d.segments[0].middle;
    return [Number(at.x.split(':').pop()) / 6400, Number(at.y.split(':').pop()) / 6400];
  }, made.id);
  // The band along a line or an arc is picked; the text on it is not, so the click is just off it.
  await clickPlan(anna, mx, my);
  await anna.waitForSelector(`#pv-canvas g.dim[data-dim="${made.id}"][data-picked="yes"]`);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`#pv-canvas g.dim[data-dim="${id}"]`), made.id);
}
for (const id of eqWalls) {
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await pickAt(anna, id, 0.5);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((wall) => !document.querySelector(`g.element[data-id="${wall}"]`), id);
}
for (const id of angGrids) {
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const bubble = await boxOf(anna.locator(`${gridGroup(id)} circle.bub`), `grid ${id}'s bubble`);
  await anna.mouse.click(bubble.x + bubble.width / 2, bubble.y + bubble.height / 2);
  await anna.waitForSelector(`${gridGroup(id)}[data-picked="yes"]`);
  await anna.waitForSelector('#ribbon >> text=Delete');
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((at) => !document.querySelector(at), gridGroup(id));
}
check((await dimListing()).length === 0, 'Anna deletes the dimensions, the walls and the grids, and the server lists no dimension');
await ben.click('#browser [data-act="view"][data-a="l1"]');
console.log('\n   Roofs, on a rectangle');
// Covers: app/tools/architecture/roof.js crates/construct-roofs/ crates/construct-api/src/cloud/roofs.rs
//   crates/construct-regen/src/roofs.rs crates/construct-regen/src/roof_plan.rs crates/construct-types/
//   crates/construct-materials/ crates/construct-regen/src/catalog.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
// Anna makes a gable roof over the seed building, of a type she chooses in the roof tool's options;
// Ben sees it, its ridge drawn from its record. A roof the server refuses (hips) is turned back in the
// server's words beside the tool, and nothing is drawn wrongly. She picks the roof, reads its area,
// and lets go of it; only then does Ben pick it and change its pitch, and Anna sees the new pitch
// and slope area. Ben lets go; Anna deletes the roof and undoes the delete, and a fresh load of
// Ben's page agrees.
const roofHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await roofHome(anna);
await roofHome(ben);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:roof"]');
const roofTypeField = '#pv-side select[data-key="roof-type"]';
await anna.waitForSelector(`${roofTypeField} option[value="roof-steel-rafter-150"]`, { state: 'attached' });
check(
  (await asAnna('roof-types')).types.length === 2 && (await anna.locator(`${roofTypeField} option`).count()) === 2,
  'the roof tool has the server make its default roof types through the log, and offers them',
);
await anna.locator(roofTypeField).selectOption({ label: 'Sheet steel on 150 rafters' });
await anna.waitForSelector('#pv-side [data-roof-layers="roof-steel-rafter-150"]');
check(
  (await anna.locator('#pv-side [data-roof-layers="roof-steel-rafter-150"] tr').count()) === 3 &&
    (await anna.locator('#pv-side select[data-key="roof-form"]').inputValue()) === 'gable',
  'Anna chooses the steel roof type, and the palette lists its three layers, outside first, and a gable',
);
const roofClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
const roofFootprint = [[0, 0], [12000, 0], [12000, 8000], [0, 8000]];
await roofClicks(anna, [...roofFootprint, roofFootprint[0]]);
await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
await anna.keyboard.press('Enter');
const roofOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'roof')?.el.id;
await ben.waitForFunction(roofOf);
const roofId = await ben.evaluate(roofOf);
const roofDrawn = (id) =>
  document.querySelector(`g.element[data-id="${id}"] path.roof[data-form="gable"]`) &&
  document.querySelector(`g.element[data-id="${id}"] [data-roof-ridge]`);
await ben.waitForFunction(roofDrawn, roofId);
pass("Anna's gable roof appears in Ben's browser, its ridge drawn from its record");
const roofRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, roofId);
check(
  roofRecord.recipe.op === 'roof' &&
    roofRecord.recipe.args.layers.type === 'layers' &&
    roofRecord.props['@type'] === 'roof-steel-rafter-150' &&
    roofRecord.props['@level'] === '1' &&
    roofRecord.recipe.args.edges.filter((edge) => edge.pitch).length === 2,
  'its record reads its layers from the type she chose, its base tied to Level 1, two edges rising',
);
await shot(ben, 'ben-roof');

const roofRead = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
// A hip roof: Anna chooses the form Hip, leaves the edges it rises from blank (every edge), and
// sketches a second footprint clear of the gable. Both browsers draw its ridge and its four hips from
// the lines the server gave; the server's quantities read it; her undo takes it away from both and her
// redo brings it back; a pitch of its own on one edge, which would meet its neighbours at a hip at two
// pitches, is turned back by name; and a last undo leaves the plan as the gable alone.
await anna.locator('#pv-side select[data-key="roof-form"]').selectOption('hip');
await anna.waitForFunction(() => document.querySelector('#pv-side input[data-key="roof-eaves"]') !== null);
await roofClicks(anna, [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500], [7000, -2300]]);
await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
await anna.keyboard.press('Enter');
const roofsOf = () => [...window.spare.elements.values()].filter((p) => p.el.kind === 'roof').map((p) => p.el.id);
await ben.waitForFunction((n) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'roof').length === n, 2);
const hipId = (await ben.evaluate(roofsOf)).find((id) => id !== roofId);
const hipDrawn = (id) => {
  const group = document.querySelector(`g.element[data-id="${id}"]`);
  const count = (kind) => group?.querySelectorAll(`[data-roof-line="${kind}"]`).length;
  return group?.querySelector('path.roof[data-form="solved"]') && count('hip') === 4 && count('ridge') === 1;
};
await ben.waitForFunction(hipDrawn, hipId);
await anna.waitForFunction(hipDrawn, hipId);
pass("Anna's hip roof appears in both browsers, its ridge and four hips drawn from the lines the server gave");
const hipBuilt = (id) => (window.spare.elements.get(id)?.shape?.displays?.[0]?.parts?.length ?? 0) >= 1;
await ben.waitForFunction(hipBuilt, hipId);
await anna.waitForFunction(hipBuilt, hipId);
pass('both browsers built the hip roof for the 3D view, each layer a part of its shape');
await shot(ben, 'ben-roof-hip');

const hipShown = await until(
  () => asAnna(`parameters/${hipId}`),
  (view) => ['roof.area', 'roof.slope-area', 'roof.ridge-height'].every((id) => view.parameters?.some((p) => p.id === id && p.from === 'read-only')),
  'the server works out the plan area, the slope area and the ridge height of the hip roof',
);
const hipPlanArea = roofRead(hipShown, 'roof.area');
const hipSlopeArea = roofRead(hipShown, 'roof.slope-area');
const hipRidge = roofRead(hipShown, 'roof.ridge-height');
check(
  /^[0-9.]+ m²$/.test(hipPlanArea) && /^[0-9.]+ m²$/.test(hipSlopeArea) && Number.parseFloat(hipSlopeArea) > Number.parseFloat(hipPlanArea) && !!hipRidge,
  `the server gives the hip roof's plan area ${hipPlanArea}, slope area ${hipSlopeArea} and ridge height ${hipRidge}`,
);
await anna.keyboard.press('Escape');
const hipAt = await onPlan(anna, 8500, -1400);
await anna.mouse.click(hipAt.x, hipAt.y);
await anna.waitForFunction(
  ([area, slope, ridge]) =>
    document.querySelector('#pv-side [data-read-only="roof.area"]')?.textContent === area &&
    document.querySelector('#pv-side [data-read-only="roof.slope-area"]')?.textContent === slope &&
    document.querySelector('#pv-side [data-read-only="roof.ridge-height"]')?.textContent === ridge,
  [hipPlanArea, hipSlopeArea, hipRidge],
);
check(
  (await anna.locator('#pv-side select[data-key="roof-own-form"]').inputValue()) === 'hip' &&
    (await anna.locator('#pv-side input[data-key^="roof-edge-pitch:"]').count()) === 4,
  "Anna's palette reads the roof as a hip roof with a pitch for each of its four edges, and the server's quantities read-only",
);
await shot(anna, 'anna-roof-hip');

// Refused by name: one edge at another pitch would meet its neighbours at a hip at two pitches.
const hipEdge = anna.locator('#pv-side input[data-key="roof-edge-pitch:1"]');
await hipEdge.fill('1:2');
await hipEdge.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="roof-edit"]');
const roofRefusal = await anna.locator('#pv-side [data-problem="roof-edit"]').textContent();
check(
  /slope at different pitches where their planes meet/.test(roofRefusal) &&
    (await anna.evaluate((id) => window.spare.elements.get(id).el.recipe.args.edges.every((e) => e.pitch === 'slope:1/4' || !e.pitch), hipId)),
  "a pitch of its own on one edge of a hip roof is turned back in the server's words, and the roof is as it was",
);
await shot(anna, 'anna-roof-refused');

// Anna's undo takes the hip roof away from both browsers and her redo brings it back, drawn as before.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
pass("Anna's undo takes the hip roof away from both browsers");
await anna.waitForSelector('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(hipDrawn, hipId);
await anna.waitForFunction(hipDrawn, hipId);
pass("Anna's redo brings the hip roof back, drawn as before in both browsers");
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`) !== null, hipId);
const hipAgain = await asAnna(`parameters/${hipId}`);
check(
  roofRead(hipAgain, 'roof.area') === hipPlanArea && roofRead(hipAgain, 'roof.slope-area') === hipSlopeArea,
  'the quantities of the redone hip roof are the same',
);

// A last undo leaves the plan as it was before the hip roof, the gable alone.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForSelector('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
// Each page gets its own wait: Ben's page showing the hip roof gone says nothing yet of Anna's, which
// takes the undo's result when the server's answer reaches her (#1434).
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), hipId);
check(
  (await ben.evaluate(roofsOf)).length === 1 && (await anna.evaluate(roofsOf)).length === 1,
  'a last undo leaves the gable roof alone in both browsers',
);
await anna.keyboard.press('Escape');

// Its area and what else the server works out of it, in units, apart from what a person sets.
const roofShown = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => view.parameters?.some((p) => p.id === 'roof.area' && p.from === 'read-only'),
  'the server works out the area of the roof',
);
const roofArea = roofRead(roofShown, 'roof.area');
const roofSlopeArea = roofRead(roofShown, 'roof.slope-area');
check(/^[0-9.]+ m²$/.test(roofArea) && roofRead(roofShown, 'roof.pitch') !== undefined, `the server gives its area in the document's units, ${roofArea}`);
const roofAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="roof.area"]')?.textContent === shown;
// Picked in its overhang, where no wall is: the roof alone is there.
const roofAtAnna = await onPlan(anna, -150, 4000);
await anna.mouse.click(roofAtAnna.x, roofAtAnna.y);
await anna.waitForFunction(roofAreaIs, roofArea);
check(
  (await anna.locator('#pv-side input[data-key="roof-own-pitch"]').inputValue()) === '1:4' &&
    (await anna.locator('#pv-side input[data-key="roof-own-overhang"]').inputValue()) === '300 mm',
  "Anna's palette shows its pitch and overhang as typed, and its area read-only",
);
// An uneven gable: edge 1 at 1:3 against edge 3 at 1:4; Ben sees both pitches and the same gable drawn.
const gableEdge = anna.locator('#pv-side input[data-key="roof-edge-pitch:1"]');
await gableEdge.fill('1:3');
await gableEdge.press('Enter');
await ben.waitForFunction(
  (id) => {
    const edges = window.spare.elements.get(id)?.el.recipe.args.edges;
    return edges?.[0].pitch === 'slope:1/3' && edges[2].pitch === 'slope:1/4';
  },
  roofId,
);
const roofUneven = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => roofRead(view, 'roof.slope-area') !== roofSlopeArea,
  "the server works out the uneven gable's slope area",
);
await ben.waitForFunction(roofDrawn, roofId);
check(
  roofRead(roofUneven, 'roof.area') === roofArea,
  "Anna's pitch of its own on one face makes an uneven gable in Ben's browser, with the same area in plan",
);
const roofUnevenArea = roofRead(roofUneven, 'roof.slope-area');
await shot(anna, 'anna-roof-area');
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', roofId);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), roofId);
pass('Anna lets go of the roof, and Ben sees it free');

// Ben changes its pitch; Anna sees the new pitch and the new slope area, and the same area in plan.
const roofAtBen = await onPlan(ben, -150, 4000);
await ben.mouse.click(roofAtBen.x, roofAtBen.y);
await ben.waitForFunction(roofAreaIs, roofArea);
const roofPitch = ben.locator('#pv-side input[data-key="roof-own-pitch"]');
await roofPitch.fill('1:2');
await roofPitch.press('Enter');
await anna.waitForFunction(
  (id) => window.spare.elements.get(id)?.el.recipe.args.edges[0].pitch === 'slope:1/2',
  roofId,
);
const roofSteeper = await until(
  () => asAnna(`parameters/${roofId}`),
  (view) => roofRead(view, 'roof.slope-area') !== roofUnevenArea,
  'the server works out the new slope area',
);
check(
  roofRead(roofSteeper, 'roof.area') === roofArea && /^[0-9.]+ m²$/.test(roofRead(roofSteeper, 'roof.slope-area')),
  "Ben's new pitch reaches Anna's browser, with a new slope area and the same area in plan",
);
await shot(ben, 'ben-roof-pitch');

// Ben lets go; Anna deletes the roof, and her undo puts it back.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), roofId);
const roofAtAnnaAgain = await onPlan(anna, -150, 4000);
await anna.mouse.click(roofAtAnnaAgain.x, roofAtAnnaAgain.y);
await anna.waitForFunction(roofAreaIs, roofArea);
await anna.waitForSelector('#ribbon >> text=Delete');
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), roofId);
pass("Anna deletes the roof, and it is gone from Ben's plan");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(roofDrawn, roofId);
await anna.waitForFunction(roofDrawn, roofId);
pass("Anna's undo puts the roof back, in both browsers");

// A fresh load agrees: the same roof, pitch and ridge, drawn from the server's records.
await ben.reload();
await ben.waitForSelector('html[data-stack="ready"]');
await roofHome(ben);
await ben.waitForFunction(roofDrawn, roofId);
const roofReloaded = await ben.evaluate((id) => window.spare.elements.get(id).el, roofId);
check(
  roofReloaded.recipe.args.edges[0].pitch === 'slope:1/2' && roofReloaded.recipe.args.edges[2].pitch === 'slope:1/2',
  'a fresh load of Ben’s page shows the same roof, at the pitch Ben gave it',
);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the roof's included, matches the server's`);
}

console.log('\n   Stairs');
// Covers: app/tools/architecture/stair.js crates/construct-stairs/ crates/construct-api/src/cloud/stairs.rs
//   crates/construct-regen/src/stairs.rs crates/construct-regen/src/stair_plan.rs app/tools/project/levels.js
//   crates/construct-levels/ crates/construct-api/src/cloud/levels.rs crates/construct-regen/src/levels.rs
//   crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Ben makes a level 400 mm above Level 1. Anna picks the stair tool, chooses it for the top and clicks
// twice: no count of risers fits 400 mm, and the server's refusal, with the nearest heights that work,
// stands under the tool's options; nothing is drawn. Ben moves the level up to 3.1 m; Anna chooses a
// main private stairway and clicks again, and the stair is made: Ben sees it with the riser count the
// server gives, its treads solid below the plan's cut plane and dashed above it, its cut line and its
// walking line with the arrow. Ben moves the level to 3.5 m and both see it laid out again, with more
// risers. Anna makes it an L, takes that back with her undo and does it again with her redo, and
// deletes it; Ben removes the level. Nobody changes what the other touched in the last 30 s without
// the other letting go first (a pick of a stair claims nothing).
const stairsOf = async () => (await asAnna('stairs')).stairs;
const stairLevels = async () => asAnna('levels');
const stairBaseLevel = (await stairLevels()).find((l) => l.id === '1');
const stairBase = Number.parseFloat(stairBaseLevel.shown);
check(stairBaseLevel.shown === `${stairBase} mm`, `Level 1's elevation is read as the server shows it, ${stairBaseLevel.shown}`);
await roofHome(anna);
await roofHome(ben);
const stairLevelDialog = async () => {
  await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await ben.locator('#ribbon [data-act="stacklevels"]').click();
  await ben.waitForSelector(`${manager} [data-key="new-level-name"]`);
};
const stairLevelClose = async () => {
  await closeDialog();
  await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await stairLevelDialog();
await makeLevel('Stair top', `${stairBase + 400} mm`);
await levelSection('Stair top').waitFor();
await stairLevelClose();
const stairTop = (await stairLevels()).find((l) => l.name === 'Stair top');
check(stairTop.shown === `${stairBase + 400} mm`, 'Ben makes a level 400 mm above Level 1');

await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:stair"]');
const stairField = (key) => `#pv-side [data-key="stair-${key}"]`;
await anna.waitForSelector(`${stairField('category')} option[value="main-private"]`, { state: 'attached' });
await anna.waitForSelector(`${stairField('top')} option[value="${stairTop.id}"]`, { state: 'attached' });
const stairRules = await asAnna('stairs');
check(
  (await anna.locator(`${stairField('category')} option`).count()) === stairRules.categories.length &&
    (await anna.locator('#pv-side [data-stair-rules]').textContent()).includes('D1/AS1') &&
    (await anna.locator(stairField('category')).inputValue()) === 'common',
  "the stair tool offers the rule set's categories as the server lists them, a common stairway first, and names the code",
);
await anna.locator(stairField('top')).selectOption(stairTop.id);
await anna.waitForFunction((id) => document.querySelector('#pv-side [data-key="stair-top"]')?.value === id, stairTop.id);
// Two clicks, as a person makes a stair: the foot of its first riser, then a point in the direction it runs.
const stairClicks = async (page, from, to) => {
  for (const [x, y] of [from, to]) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
const stairFrom = [13300, 6000];
const stairTo = [13300, 5000];
await stairClicks(anna, stairFrom, stairTo);
await anna.waitForSelector('#pv-side [data-problem="stair-draw"]');
const stairRefusal = await anna.locator('#pv-side [data-problem="stair-draw"]').textContent();
check(
  /^No count of risers lays out a rise of 400 mm on a common stairway/.test(stairRefusal) &&
    /the nearest floor-to-floor heights that work are \d+ mm and \d+ mm\.$/.test(stairRefusal),
  `a rise no count of risers fits is refused in the server's words, with the nearest heights that work: ${stairRefusal}`,
);
check(
  (await stairsOf()).length === 0 && !(await ben.evaluate(() => [...window.spare.elements.values()].some((p) => p.el.kind === 'stair'))),
  'and nothing is made, for Ben or on the server',
);

// Ben moves the level by typing its elevation and pressing Enter, once the dialog shows the level as it
// stands. A dialog that was drawn again between the typing and the Enter (a log entry reached it) has
// the old value back, so he types it again, as a person would.
const moveStairTop = async (typed) => {
  const want = `${Math.round(Number.parseFloat(typed) * 1000)} mm`;
  const topAt = async () => (await stairLevels()).find((l) => l.id === stairTop.id);
  await stairLevelDialog();
  const field = ben.locator(`${manager} [data-key="level-elevation:${stairTop.id}"]`);
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const now = (await topAt()).shown;
    await ben.waitForFunction(([key, shown]) => document.querySelector(key)?.value === shown, [`${manager} [data-key="level-elevation:${stairTop.id}"]`, now]);
    await field.fill(typed);
    await field.press('Enter');
    for (let tries = 0; tries < 30; tries += 1) {
      if ((await topAt()).shown === want) {
        await stairLevelClose();
        return;
      }
      await ben.waitForTimeout(100);
    }
  }
  const problems = await ben.evaluate(() => [...document.querySelectorAll('#stack-manage [data-problem]')].map((n) => n.textContent).join(' | '));
  throw new Error(`FAILED: the stair's top level moves to ${typed} (levels now ${JSON.stringify(await stairLevels())}; the dialog says: ${problems}; the field: ${await field.inputValue()})`);
};
await moveStairTop(`${(stairBase + 3100) / 1000} m`);
await anna.locator(stairField('category')).selectOption('main-private');
await stairClicks(anna, stairFrom, stairTo);
const stairOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'stair')?.el.id;
await ben.waitForFunction(stairOf);
const stairId = await ben.evaluate(stairOf);
const stairDrawn = (id) =>
  document.querySelector(`g.element[data-id="${id}"] path.body.stair`) &&
  document.querySelector(`g.element[data-id="${id}"] [data-stair-walk]`) &&
  document.querySelector(`g.element[data-id="${id}"] [data-stair-arrow]`);
await ben.waitForFunction(stairDrawn, stairId);
pass("Anna's stair appears in Ben's browser, with its walking line and its arrow");
const stairView = async () => (await stairsOf()).find((s) => s.id === stairId);
const stairLaid = await stairView();
check(
  stairLaid.layout && stairLaid.refusal === null && stairLaid.category === 'main-private' && stairLaid.layout.risers === 17,
  'the server lays it out: 3100 mm of a main private stairway takes 17 risers',
);
// What a page draws of it: a line for each riser, those under the plan's cut plane solid and those over it dashed.
const stairTreads = ([id, count]) => document.querySelectorAll(`g.element[data-id="${id}"] [data-stair-tread]`).length === count;
const stairLines = (page, id, above) =>
  page.locator(`g.element[data-id="${id}"] [data-stair-tread][data-above="${above}"]`).count();
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(stairTreads, [stairId, stairLaid.layout.risers]);
  await page.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] [data-stair-cut]`), stairId);
  check(
    (await stairLines(page, stairId, false)) > 0 &&
      (await stairLines(page, stairId, true)) > 0 &&
      (await page.locator(`g.element[data-id="${stairId}"] [data-stair-cut]`).count()) === 1,
    `${name}'s plan draws a line for each of its 17 risers, solid under the cut plane and dashed over it, and the cut line`,
  );
}
await shot(ben, 'ben-stair');

// Ben picks it; his palette reads the risers, riser height and going from the server, read-only.
const stairPick = async (page, id) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await box(page, id);
  // The middle of its first run, as the server filled it (grid steps, 6400 to the millimetre).
  const middle = await page.evaluate((stair) => {
    const quad = window.spare.elements.get(stair).fill.recipe.args.pieces[0].plan;
    return [0, 1].map((axis) => quad.reduce((sum, corner) => sum + corner[axis], 0) / quad.length / 6400);
  }, id);
  const at = await onPlan(page, middle[0], middle[1]);
  await page.mouse.click(at.x, at.y);
  await page.waitForSelector('#pv-side [data-stair-element]');
};
const stairRead = (page, id) => page.locator(`#pv-side [data-read-only="${id}"]`).textContent();
const stairRows = async () => (await asAnna(`parameters/${stairId}`)).parameters;
await anna.keyboard.press('Escape');
await stairPick(ben, stairId);
await ben.waitForSelector('#pv-side [data-read-only="stair.risers"]');
const stairShown = async (id) => (await stairRows()).find((p) => p.id === id)?.shown;
check(
  (await stairRead(ben, 'stair.risers')) === '17' &&
    (await stairRead(ben, 'stair.riser-height')) === (await stairShown('stair.riser-height')) &&
    (await stairRead(ben, 'stair.going')) === (await stairShown('stair.going')) &&
    (await ben.locator('#pv-side input[data-key^="param:stair"]').count()) === 0,
  "Ben's palette shows 17 risers, the riser height and the going as the server reads them, and nothing of them can be typed",
);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Ben moves the top level to 3.4 m: the server lays the stair out again, and both pages draw what it says.
await moveStairTop(`${(stairBase + 3500) / 1000} m`);
const stairTaller = await until(stairView, (s) => s.layout?.risers === 19, 'the server lays the stair out again for 3500 mm');
check(stairTaller.layout.risers === 19, 'the level moves up and the server lays the stair out again, with 19 risers');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(stairTreads, [stairId, 19]);
  pass(`${name}'s plan draws the stair laid out again: a line for each of its 19 risers`);
}
await stairPick(ben, stairId);
await ben.waitForFunction(() => document.querySelector('#pv-side [data-read-only="stair.risers"]')?.textContent === '19');
await stairPick(anna, stairId);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="stair.risers"]')?.textContent === '19');
pass("both palettes read 19 risers from the server");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Anna lays it out as an L turning left, from her palette: a landing is drawn in both browsers.
const stairLanding = (id) => document.querySelector(`g.element[data-id="${id}"] [data-stair-landing]`);
await anna.waitForFunction((id) => !window.spare.claims.has(id) || window.spare.claims.get(id).person === window.spare.me.person.id, stairId);
await anna.locator('#pv-side select[data-key="stair-own-layout"]').selectOption('left');
await ben.waitForFunction(stairLanding, stairId);
await anna.waitForFunction(stairLanding, stairId);
check(
  (await stairView()).layout.landings.length === 1 && (await stairView()).layout.landings[0].turn === 'left',
  "Anna's L, turning left, is in both browsers, a landing drawn, and the server has laid it out",
);
await anna.waitForFunction(stairTreads, [stairId, 19]);
await ben.waitForFunction(stairTreads, [stairId, 19]);
pass('an L of 19 risers is drawn in both browsers, as the server laid it out');
await shot(ben, 'ben-stair-l');

// Her undo takes the L back to the straight stair, and her redo makes it an L again.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'stair.runs');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"] [data-stair-landing]`), stairId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"] [data-stair-landing]`), stairId);
pass("Anna's undo takes the L back to the straight stair, in both browsers");
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo');
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await ben.waitForFunction(stairLanding, stairId);
await anna.waitForFunction(stairLanding, stairId);
pass("and her redo makes it an L again, in both");

// Anna makes it an accessible stairway from her palette: its riser may be no higher than 180 mm, so
// the server lays it out in 20 risers, and both browsers draw what it says.
await anna.locator('#pv-side select[data-key="stair-own-category"]').selectOption('accessible');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.category === 'accessible', stairId);
const stairAccessible = await until(stairView, (s) => s.layout?.risers === 20, 'the server lays the accessible stairway out in 20 risers');
check(stairAccessible.category === 'accessible', 'an accessible stairway of 3500 mm takes 20 risers, as the server lays it out');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(stairTreads, [stairId, 20]);
  pass(`${name}'s plan draws a line for each of its 20 risers`);
}

// Anna narrows it to 900 mm, and both see the new width. A width its landing is too short for is turned
// back in the server's words, beside the field, and the stair keeps its width.
const stairWidth = anna.locator('#pv-side input[data-key="stair-own-width"]');
await stairWidth.fill('900 mm');
await stairWidth.press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.width === 'length:q0:5760000', stairId);
check((await stairView()).width.shown === '900 mm', "Anna's new width reaches Ben's browser and the server");
await stairWidth.fill('1200 mm');
await stairWidth.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="stair-edit"]');
check(
  /^Landing 1 turns/.test(await anna.locator('#pv-side [data-problem="stair-edit"]').textContent()) &&
    (await stairView()).width.shown === '900 mm',
  "a width the landing is too short for is turned back in the server's words, and the stair keeps its width",
);

// A fresh load agrees: the same stair, the same landing, the same treads, and every body built agrees with the server's.
await ben.reload();
await ben.waitForSelector('html[data-stack="ready"]');
await roofHome(ben);
await ben.waitForFunction(stairDrawn, stairId);
await ben.waitForFunction(stairLanding, stairId);
await ben.waitForFunction(stairTreads, [stairId, 20]);
pass("a fresh load of Ben's page draws the same stair, as an L of 20 risers");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the stair's included, matches the server's`);
}

// Anna deletes it, and Ben removes the level once nothing is tied to it.
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), stairId);
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), stairId);
pass("Anna deletes the stair, and it is gone from both plans");
await stairLevelDialog();
await ben.locator(`${manager} [data-key="level-delete:${stairTop.id}"]`).click();
await until(
  async () => (await stairLevels()).some((l) => l.id === stairTop.id),
  (still) => !still,
  "the stair's top level is deleted",
);
await stairLevelClose();
pass("Ben deletes the level, and the plan is as it was before the stair");

console.log('\n   Placed families');
// Covers: app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of her own in clear ground above the building, where the floor was, and puts a window of the
// library on it from the family tool; Ben sees the window, and the wall cut for it where this run's
// geometry cuts. Ben changes its type after Anna lets go of it, and Anna sees the new size. Anna
// deletes it and undoes the delete; a position past the wall's end is refused in words under the
// field; a fresh load agrees. Nobody changes what the other touched in the last 30 s without the
// other letting go first, and an undo claims the element it writes too.
const famKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const famWallFrom = await onPlan(anna, 6500, -1200);
const famWallTo = await onPlan(anna, 11000, -1200);
await anna.mouse.click(famWallFrom.x, famWallFrom.y);
await anna.mouse.click(famWallTo.x, famWallTo.y);
const famWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(famWallOf, famKnown);
const famWall = await ben.evaluate(famWallOf, famKnown);
await anna.keyboard.press('Escape');
pass("Anna's new wall for the family appears in Ben's browser");

await anna.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
await anna.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
const famChoices = await anna.locator('#pv-side select[data-key="family-choice"] option').allTextContents();
check(
  ['Fixed window', 'Single swing door', 'Sliding window'].every((name) => famChoices.includes(name)),
  `the family tool lists the library's door and window families: ${famChoices.join(', ')}`,
);
await anna.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Fixed window' });
await anna.waitForSelector('#pv-side select[data-key="family-type"]');
const famTypes = await anna.locator('#pv-side select[data-key="family-type"] option').allTextContents();
check(famTypes.includes('1200 x 1200') && famTypes.includes('1800 x 1200'), "and the family's types");
await anna.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '1200 x 1200' });
const famWallBox = await box(anna, famWall);
await anna.mouse.click(famWallBox.x + famWallBox.width * 0.3, famWallBox.y + famWallBox.height / 2 - 1);
const famOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(famOn, famWall);
const famId = await ben.evaluate(famOn, famWall);
await anna.keyboard.press('Escape');
const famRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, famId);
check(
  famRecord.kind === 'window' &&
    famRecord.props['@category'] === '400' &&
    famRecord.references[0].kind === 'face' &&
    /^length:q0:/.test(famRecord.props['@host.along']) &&
    famRecord.recipe.args.type === 'w1200x1200',
  "the window Anna places is in Ben's browser: a window of its family's category, hosted on a named face of her wall at an offset along it",
);
const famParts = ([id]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await ben.waitForFunction(famParts, [famId]);
await anna.waitForFunction(famParts, [famId]);
pass('and both browsers draw its frame and glass, each in its material');
if (process.env.STACK_GEOMETRY === 'kernel') {
  const famCut = (names) => names.some((n) => n.role === `tool(${famId}).head`);
  await until(async () => (await asAnna(`shape/${famWall}`)).built.result.shape?.names ?? [], famCut, 'the server cuts the wall for the window');
  await ben.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [famWall, famId],
  );
  pass("the window cuts the wall, on the server and as Ben's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the wall's cut)");
}
await shot(ben, 'ben-window');

// The size of what is drawn, along the wall: its shape's bounds as a page holds them.
const famSize = (page) =>
  page.evaluate((id) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return Math.max(max[0] - min[0], max[1] - min[1]);
  }, famId);
const famPick = async (page, id) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-family-properties="${id}"] select[data-key="family-retype"]`);
};
const famLetGo = async (page, other) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await other.waitForFunction((id) => !window.spare.claims.has(id), famId);
};
const famSizeBefore = await famSize(anna);
await famPick(anna, famId);
// The category is read from the server after the palette opens, so the wait names it.
await anna.waitForFunction(() => document.querySelector('#pv-side')?.textContent.includes('Windows'));
check((await anna.locator('#pv-side').textContent()).includes('Windows'), "Anna's palette gives the window its family's category, Windows");
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', famId);
await famLetGo(anna, ben);
pass('Anna lets go of the window, and Ben sees it free');
await famPick(ben, famId);
await ben.locator('#pv-side select[data-key="family-retype"]').selectOption({ label: '1800 x 1200' });
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.type === 'w1800x1200', famId);
await anna.waitForFunction(
  ([id, before]) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return Math.max(max[0] - min[0], max[1] - min[1]) === before + 600;
  },
  [famId, famSizeBefore],
);
pass("Ben changes its type to 1800 x 1200, and Anna's browser draws the new size");
await famLetGo(ben, anna);

// Anna deletes it and undoes the delete.
await famPick(anna, famId);
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), famId);
pass("Anna deletes the window, and it is gone from Ben's plan");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'family.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(famParts, [famId]);
await anna.waitForFunction(famParts, [famId]);
pass('and her undo puts it back, in both browsers');
// The undo wrote the window, so it is Anna's for 30 s: she works on it, and Ben leaves it.
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', famId);

// A point past the wall's end is refused in words, under the field, and nothing changes.
await famPick(anna, famId);
const famAlong = '#pv-side input[data-key="family-along"]';
await anna.locator(famAlong).fill('4900 mm');
await anna.locator(famAlong).press('Enter');
await anna.waitForSelector(`#pv-side [data-problem="family:${famId}"]`);
const famWords = await anna.locator(`#pv-side [data-problem="family:${famId}"]`).textContent();
check(famWords === `family ${famId}: its point is past the wall's end, off the wall that hosts it`, `the refusal reads: ${famWords}`);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.props['@host.along'], famId)) ===
    famRecord.props['@host.along'],
  'and the window is where it was',
);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A fresh load agrees: same record, same type, nothing built differently.
const famFresh = await signIn('anna');
await famFresh.waitForFunction(famParts, [famId]);
const famHere = await anna.evaluate((id) => window.spare.elements.get(id).hash, famId);
check(
  (await famFresh.evaluate((id) => window.spare.elements.get(id).hash, famId)) === famHere,
  "a fresh load holds the window's record as Anna's page does",
);
await famFresh.waitForFunction((id) => window.spare.elements.get(id).el.recipe.args.type === 'w1800x1200', famId);
pass('at the type Ben gave it');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben], ['the fresh load', famFresh]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`   built differently on ${name}'s page: ${mismatched.map((m) => m.id).join(', ')}`);
  if (mismatched.length > 0) {
    console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  }
  check(mismatched.length === 0, `every body ${name}'s page built, the window's included, matches the server's`);
}

console.log('\n   Families in the document');
// Covers: app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   crates/construct-doorgen/ app/tools/project/families.js app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Ben makes door types from a spec in the Families dialog (a spec the server refuses is shown in its
// words); Anna's family tool lists them too. One family of two types: the first made, undone and
// redone, the second added to it. Anna places the first type in the wall of the last section; it is
// listed as placed in Ben's dialog and cuts the wall where this run's geometry cuts. A remove of the
// placed family is refused by its name. Ben swaps the door to the second type and the opening
// follows (undo and redo); he deletes it and removes the family (undo and redo). Nobody changes what
// the other touched in the last 30 s without the other letting go first.
const dfamTypes = async () => (await asAnna('families')).find((f) => f.name === 'Test doors');
const dfamNames = async () => (await asAnna('families')).filter((f) => f.in_document).map((f) => f.name);
const dfamSection = (name) => ben.locator(`${manager} section[data-family]`).filter({ has: ben.locator('b', { hasText: name }) });
const dfamField = (key) => ben.locator(`${manager} [data-key="gen-${key}"]`);
const dfamMake = async ({ into = '', name = '', mark, width, height }) => {
  await dfamField('template').selectOption('single-swing-door');
  await dfamField('family').selectOption(into);
  if (into === '') await dfamField('name').fill(name);
  await dfamField('mark').fill(mark);
  await dfamField('width').fill(width);
  await dfamField('height').fill(height);
  await ben.locator(`${manager} [data-key="gen-go"]`).click();
};
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stackfamilies"]').click();
await ben.waitForSelector(`${manager} [data-key="gen-mark"]`);
await ben.waitForSelector(`${manager} section[data-library-family]`);
const dfamServer = await asAnna('families');
const dfamShown = await ben
  .locator(`${manager} section[data-family] > .stack-line > b, ${manager} section[data-library-family] > .stack-line > b`)
  .allTextContents();
check(
  dfamServer.length === dfamShown.length && dfamServer.every((f) => dfamShown.includes(f.name)),
  "the dialog lists the server's families, the model's and the library's, and no others",
);
check(
  (await dfamSection('Fixed window').textContent()).includes('1 copy placed') &&
    (await ben.locator(`${manager} section[data-library-family]`).count()) >= 1,
  "the window of the last section is listed as held, with its copy placed, and the library's other families beside it",
);

// A spec the server refuses is shown in its words, under the form and as the toast.
await dfamField('template').selectOption('single-swing-door');
await dfamField('name').fill('Test doors');
await dfamField('mark').fill('T1');
await dfamField('width').fill('wide');
await dfamField('height').fill('2100 mm');
await ben.locator(`${manager} [data-key="gen-go"]`).click();
await ben.waitForSelector(`${manager} [data-problem="famgen"]`);
await problemIs('famgen', 'a spec the server refuses is shown in its words, and nothing is made');
check(!(await dfamNames()).includes('Test doors'), 'and the model holds no such family');

// Made from a spec, listed in both browsers.
await dfamMake({ name: 'Test doors', mark: 'T1', width: '900 mm', height: '2100 mm' });
await dfamSection('Test doors').waitFor();
const dfam = await until(dfamTypes, (f) => f?.in_document && f.types.length === 1, 'the server lists the generated family');
check(
  dfam.kind === 'door' && dfam.source === 'generated:single-swing-door' && dfam.placed === 0,
  'Ben makes a door type from a spec: a door family of the model, made by the generator, none placed',
);
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
await anna.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="family-choice"] option')].some((o) => o.textContent === 'Test doors'),
);
pass("the new door type is listed in Ben's dialog and in Anna's family tool");
// The dialog's scrim covers the undo button: close it, undo and redo, and open it again.
await closeDialog();
await undoRedo('A generated door type', dfamNames, (names) => !names.includes('Test doors'), (names) => names.includes('Test doors'));
await ben.locator('#ribbon [data-act="stackfamilies"]').click();
await ben.waitForSelector(`${manager} [data-key="gen-mark"]`);
await dfamSection('Test doors').waitFor();
pass('the generated family is listed again once redone, in the dialog');

// A second type of the same family.
await dfamMake({ into: dfam.id, mark: 'T2', width: '1200 mm', height: '2100 mm' });
const dfam2 = await until(dfamTypes, (f) => f?.types.length === 2, 'the second type is listed');
await ben.waitForFunction(
  (id) => document.querySelectorAll(`#stack-manage ul[data-family-types="${id}"] li`).length === 2,
  dfam.id,
);
pass('a second type made into the same family is listed with the first');
const [dfamOne, dfamTwo] = dfam2.types.map((t) => t.key);

// Anna places the first type in the wall.
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="family-choice"] option')].some((o) => o.textContent === 'Test doors'),
);
await anna.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Test doors' });
await anna.waitForSelector('#pv-side select[data-key="family-type"]');
await anna.locator('#pv-side select[data-key="family-type"]').selectOption(dfamOne);
const dfamWallBox = await box(anna, famWall);
await anna.mouse.click(dfamWallBox.x + dfamWallBox.width * 0.75, dfamWallBox.y + dfamWallBox.height / 2 - 1);
const dfamOn = ([wall, family]) =>
  [...window.spare.elements.values()].find(
    (p) => p.el.recipe.op === 'family.instance' && p.el.recipe.args.family_id === family && p.el.references?.[0]?.element === wall,
  )?.el.id;
await ben.waitForFunction(dfamOn, [famWall, dfam.id]);
const dfamId = await ben.evaluate(dfamOn, [famWall, dfam.id]);
await anna.keyboard.press('Escape');
const dfamParts = (id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await ben.waitForFunction(dfamParts, dfamId);
await anna.waitForFunction(dfamParts, dfamId);
check(
  (await ben.evaluate((id) => window.spare.elements.get(id).el, dfamId)).kind === 'door',
  "Anna places the generated type in the wall: a door in Ben's browser, drawn in both",
);
if (process.env.STACK_GEOMETRY === 'kernel') {
  const dfamCut = (names) => names.some((n) => n.role === `tool(${dfamId}).head`);
  await until(async () => (await asAnna(`shape/${famWall}`)).built.result.shape?.names ?? [], dfamCut, 'the server cuts the wall for the generated door');
  await ben.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [famWall, dfamId],
  );
  pass("the generated door cuts the wall, on the server and as Ben's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the wall's cut)");
}
await ben.waitForFunction(
  (id) => /1 copy placed/.test(document.querySelector(`#stack-manage section[data-family="${id}"]`)?.textContent ?? ''),
  dfam.id,
);
pass("and the family is listed as placed in Ben's dialog");

// Anna lets go of the door; a remove of the placed family is refused by its name.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), dfamId);
await dfamSection('Test doors').locator('[data-act="stackfamilyremove"]').click();
await ben.waitForSelector(`${manager} [data-problem="famdoc:${dfam.id}"]`);
const dfamWords = await ben.locator(`${manager} [data-problem="famdoc:${dfam.id}"]`).textContent();
check(dfamWords.startsWith('Test doors is still placed'), `a remove of the placed family is refused by its name: ${dfamWords}`);
await problemIs(`famdoc:${dfam.id}`, 'and the refusal is also the toast');
check((await dfamNames()).includes('Test doors'), 'and the family is still held');
await closeDialog();

// Ben swaps the door to the second type; the opening follows.
const dfamSize = (page) =>
  page.evaluate((id) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return Math.max(max[0] - min[0], max[1] - min[1]);
  }, dfamId);
const dfamWas = await dfamSize(ben);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const dfamAt = await box(ben, dfamId);
await ben.mouse.click(dfamAt.x + dfamAt.width / 2, dfamAt.y + dfamAt.height / 2);
await ben.waitForSelector(`#pv-side [data-family-properties="${dfamId}"] select[data-key="family-swap"]`);
await ben.locator('#pv-side select[data-key="family-swap"]').selectOption(`${dfam.id}|${dfamTwo}`);
await anna.waitForFunction(([id, ty]) => window.spare.elements.get(id)?.el.recipe.args.type === ty, [dfamId, dfamTwo]);
await anna.waitForFunction(
  ([id, before]) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return Math.max(max[0] - min[0], max[1] - min[1]) === before + 300;
  },
  [dfamId, dfamWas],
);
pass("Ben swaps the door to the second type, and Anna's browser draws the wider door");
if (process.env.STACK_GEOMETRY === 'kernel') {
  await until(
    async () => (await asAnna(`shape/${famWall}`)).built.result.shape?.names ?? [],
    (names) => names.some((n) => n.role === `tool(${dfamId}).head`),
    'the wall is still cut for the swapped door',
  );
  pass('and the wall is cut for the wider door');
}
const dfamType = () => anna.evaluate((id) => window.spare.elements.get(id)?.el.recipe.args.type, dfamId);
await undoRedo('A swap', dfamType, (ty) => ty === dfamOne, (ty) => ty === dfamTwo);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), dfamId);

// Ben deletes the door, and removes the family that is no longer placed; undo and redo take it back.
const dfamAgain = await box(ben, dfamId);
await ben.mouse.click(dfamAgain.x + dfamAgain.width / 2, dfamAgain.y + dfamAgain.height / 2);
await ben.waitForSelector(`#pv-side [data-family-properties="${dfamId}"]`);
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), dfamId);
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stackfamilies"]').click();
await ben.waitForFunction(
  (id) => /0 copies placed/.test(document.querySelector(`#stack-manage section[data-family="${id}"]`)?.textContent ?? ''),
  dfam.id,
);
await dfamSection('Test doors').locator('[data-act="stackfamilyremove"]').click();
await until(dfamNames, (names) => !names.includes('Test doors'), 'the family is removed');
await dfamSection('Test doors').waitFor({ state: 'detached' });
await anna.waitForFunction(
  () => ![...document.querySelectorAll('#pv-side select[data-key="family-choice"] option')].some((o) => o.textContent === 'Test doors'),
);
pass("the family is removed once nothing places it, and it is gone from the dialog and from Anna's family tool");
await closeDialog();
await undoRedo('A remove', dfamNames, (names) => names.includes('Test doors'), (names) => !names.includes('Test doors'));
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`   built differently on ${name}'s page: ${mismatched.map((m) => m.id).join(', ')}`);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the generated door's included, matches the server's`);
}

console.log('\n   Components');
// Covers: app/tools/architecture/component.js app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna puts a desk beside the wall of the last section, and hangs a basin on that wall's face, from the
// Component tool; Ben sees both, the desk of its family's category (furniture), standing on
// a level at the point she clicked and turned half a turn, the basin of plumbing fixtures hung on a named face
// of the wall. Ben changes the desk's type and turns it; Anna sees the new size. Ben deletes it and undoes the
// delete; a point that is not whole millimetres is refused in words under the field; a fresh load agrees.
// Nobody changes what the other touched in the last 30 s without the other letting go first, and an undo
// claims the element it writes too.
const cmpKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:component"]');
await anna.waitForSelector('#pv-side select[data-key="component-category"] option', { state: 'attached' });
const cmpCategories = await anna.locator('#pv-side select[data-key="component-category"] option').allTextContents();
check(
  ['Furniture', 'Casework', 'Plumbing fixtures', 'Lighting fixtures', 'Planting', 'Generic models'].every((name) => cmpCategories.includes(name)),
  `the component tool lists the library's categories: ${cmpCategories.join(', ')}`,
);
await anna.locator('#pv-side select[data-key="component-category"]').selectOption({ label: 'Furniture' });
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="component-family"] option')].some((o) => o.textContent === 'Desk'),
);
const cmpFamilies = await anna.locator('#pv-side select[data-key="component-family"] option').allTextContents();
check(['Desk', 'Chair', 'Bed', 'Sofa'].every((name) => cmpFamilies.includes(name)), `and the furniture in it: ${cmpFamilies.join(', ')}`);
await anna.locator('#pv-side select[data-key="component-family"]').selectOption({ label: 'Desk' });
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="component-type"] option')].some((o) => o.textContent === '1500 x 750'),
);
await anna.locator('#pv-side select[data-key="component-type"]').selectOption({ label: '1500 x 750' });
await anna.locator('#pv-side select[data-key="component-turn"]').selectOption({ label: '180°' });

// The desk goes on the clear side of her wall, its back toward it: the click is the middle of the desk.
const cmpDesk = await onPlan(anna, 9000, -700);
await anna.mouse.click(cmpDesk.x, cmpDesk.y);
const cmpOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.props['@category'] === '1700' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cmpOf, cmpKnown);
const cmpId = await ben.evaluate(cmpOf, cmpKnown);
const cmpRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, cmpId);
check(
  cmpRecord.kind === 'family' &&
    cmpRecord.recipe.args.type === 'd1500x750' &&
    cmpRecord.props['@place.turn'] === 'angle:1620000000' &&
    (cmpRecord.references ?? []).length === 0 &&
    Math.abs(cmpRecord.placement.x - 9000) <= 100 &&
    Math.abs(cmpRecord.placement.y + 700) <= 100,
  "the desk Anna places is in Ben's browser: furniture on no wall, at the point she clicked, turned half a turn",
);
const cmpParts = ([id]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await ben.waitForFunction(cmpParts, [cmpId]);
await anna.waitForFunction(cmpParts, [cmpId]);
pass('and both browsers draw its top and its legs, each in its material');

// The basin hangs on the wall's face: it is a click on the wall, the side clicked the side it hangs on.
await anna.locator('#pv-side select[data-key="component-category"]').selectOption({ label: 'Plumbing fixtures' });
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="component-family"] option')].some((o) => o.textContent === 'Basin'),
);
await anna.locator('#pv-side select[data-key="component-family"]').selectOption({ label: 'Basin' });
await anna.waitForFunction(() =>
  [...document.querySelectorAll('#pv-side select[data-key="component-type"] option')].some((o) => o.textContent === 'Standard'),
);
await anna.locator('#pv-side select[data-key="component-type"]').selectOption({ label: 'Standard' });
check(
  (await anna.locator('#pv-side select[data-key="component-turn"]').count()) === 0,
  'a family that hangs on a wall has no turn to choose: its wall turns it',
);
const cmpWallBox = await box(anna, famWall);
await anna.mouse.click(cmpWallBox.x + cmpWallBox.width * 0.8, cmpWallBox.y + cmpWallBox.height / 2 + 1);
const cmpBasinOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.props['@category'] === '1900' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cmpBasinOf, cmpKnown);
const cmpBasin = await ben.evaluate(cmpBasinOf, cmpKnown);
await anna.keyboard.press('Escape');
const cmpBasinRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, cmpBasin);
check(
  cmpBasinRecord.kind === 'family' && cmpBasinRecord.recipe.args.type === 'standard',
  `the basin Anna hangs is in Ben's browser, of the type she chose (${cmpBasinRecord.kind}, ${cmpBasinRecord.recipe.args.type})`,
);
check(
  cmpBasinRecord.references.length === 1 &&
    cmpBasinRecord.references[0].kind === 'face' &&
    cmpBasinRecord.references[0].element === famWall &&
    /^length:q0:/.test(cmpBasinRecord.props['@host.along']),
  `hung on a named face of her wall at an offset along it (${JSON.stringify(cmpBasinRecord.references)}, ${cmpBasinRecord.props['@host.along']})`,
);
await ben.waitForFunction(cmpParts, [cmpBasin]);
await anna.waitForFunction(cmpParts, [cmpBasin]);
pass('and both browsers draw it');
if (process.env.STACK_GEOMETRY === 'kernel') {
  await until(
    async () => (await asAnna(`shape/${famWall}`)).built.result.shape?.names ?? [],
    (names) => !names.some((n) => n.role.startsWith(`tool(${cmpBasin})`)),
    'the server cuts nothing from the wall for the basin',
  );
  await ben.waitForFunction(
    ([wall, basin]) => !window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role.startsWith(`tool(${basin})`)),
    [famWall, cmpBasin],
  );
  pass("the basin takes nothing from the wall, on the server and as Ben's page builds it");
}
await shot(ben, 'ben-components');

// Ben retypes the desk, and turns it: Anna sees the new size and the new turn.
const cmpSize = (page) =>
  page.evaluate((id) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return [max[0] - min[0], max[1] - min[1]];
  }, cmpId);
const cmpSizeBefore = await cmpSize(anna);
const cmpPick = async (page, id) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-family-properties="${id}"] select[data-key="family-retype"]`);
};
await cmpPick(ben, cmpId);
await ben.locator('#pv-side select[data-key="family-retype"]').selectOption({ label: '1800 x 800' });
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.type === 'd1800x800', cmpId);
await anna.waitForFunction(
  ([id, before]) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return max[0] - min[0] === before[0] + 300 && max[1] - min[1] === before[1] + 50;
  },
  [cmpId, cmpSizeBefore],
);
pass("Ben changes the desk's type to 1800 x 800, and Anna's browser draws the new size");
await ben.locator('#pv-side select[data-key="family-turn"]').selectOption({ label: '270°' });
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@place.turn'] === 'angle:2430000000', cmpId);
await anna.waitForFunction(
  ([id, before]) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return max[0] - min[0] === before[1] + 50 && max[1] - min[1] === before[0] + 300;
  },
  [cmpId, cmpSizeBefore],
);
pass('and turns it three quarters round, and her browser draws it across, long way along y');

// A point that is not whole millimetres is refused in words, under the field, and nothing changes.
const cmpX = '#pv-side input[data-key="family-point-x"]';
await ben.locator(cmpX).fill('9000.5 mm');
await ben.locator(cmpX).press('Enter');
await ben.waitForSelector(`#pv-side [data-problem="family:${cmpId}"]`);
const cmpWords = await ben.locator(`#pv-side [data-problem="family:${cmpId}"]`).textContent();
check(cmpWords.includes('is not a whole number of millimetres'), `the refusal reads: ${cmpWords}`);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.placement.x, cmpId)) === cmpRecord.placement.x,
  'and the desk is where it was',
);

// Ben deletes the desk, and undoes the delete.
await cmpPick(ben, cmpId);
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), cmpId);
pass("Ben deletes the desk, and it is gone from Anna's plan");
await ben.waitForFunction(() => window.spare.steps.undo?.cmd === 'family.delete');
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(cmpParts, [cmpId]);
await ben.waitForFunction(cmpParts, [cmpId]);
pass('and his undo puts it back, in both browsers');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A fresh load agrees: the same records, the same type and turn, nothing built differently.
const cmpFresh = await signIn('anna');
await cmpFresh.waitForFunction(cmpParts, [cmpId]);
await cmpFresh.waitForFunction(cmpParts, [cmpBasin]);
for (const id of [cmpId, cmpBasin]) {
  const here = await anna.evaluate((x) => window.spare.elements.get(x).hash, id);
  check(
    (await cmpFresh.evaluate((x) => window.spare.elements.get(x).hash, id)) === here,
    `a fresh load holds ${id}'s record as Anna's page does`,
  );
}
await cmpFresh.waitForFunction((id) => window.spare.elements.get(id).el.props['@place.turn'] === 'angle:2430000000', cmpId);
pass('at the turn Ben gave the desk');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben], ['the fresh load', cmpFresh]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the desk's and the basin's included, matches the server's`);
}

console.log('\n   Openings and shafts');
// Covers: app/tools/architecture/opening.js crates/construct-openings/
//   crates/construct-api/src/cloud/openings.rs crates/construct-regen/src/voids.rs
//   app/tools/architecture/floor.js crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of her own below the building and cuts an opening in it from the opening tool;
// Ben sees the opening, and the wall cut for it where this run's geometry cuts. She draws a floor
// above the building, with an opening in it; Ben, after clicking off whatever he had, makes a shaft
// through it from the shaft tool, and Anna's browser draws the floor with the shaft's hole and
// reads its area, which has dropped by exactly the shaft's. She deletes the shaft and undoes the
// delete; a position beside the wall's end is refused in words under the field; Ben resizes the
// opening once she has let go of it; a fresh load agrees. Nobody changes what the other touched in
// the last 30 s without the other letting go first, and an undo claims the element it writes too.
const opKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const opWallFrom = await onPlan(anna, 7000, 9000);
const opWallTo = await onPlan(anna, 11000, 9000);
await anna.mouse.click(opWallFrom.x, opWallFrom.y);
await anna.mouse.click(opWallTo.x, opWallTo.y);
const opWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(opWallOf, opKnown);
const opWall = await ben.evaluate(opWallOf, opKnown);
await anna.keyboard.press('Escape');
pass("Anna's wall for the opening appears in Ben's browser");

// The opening tool: its size is typed in the palette, and the click is the middle of the opening.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:opening"]');
const opWidthField = '#pv-side input[data-key="opening-tool-width"]';
await anna.waitForSelector(opWidthField);
check(
  (await anna.locator(opWidthField).inputValue()) === '1000 mm' &&
    (await anna.locator('#pv-side input[data-key="opening-tool-sill"]').inputValue()) === '900 mm',
  "the opening tool's palette offers a width, a height and a sill height",
);
await anna.locator(opWidthField).fill('1200 mm');
await anna.locator(opWidthField).press('Enter');
const opWallBox = await box(anna, opWall);
await anna.mouse.click(opWallBox.x + opWallBox.width * 0.3, opWallBox.y + opWallBox.height / 2 - 1);
const opOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'opening.wall' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(opOn, opWall);
const opId = await ben.evaluate(opOn, opWall);
await anna.keyboard.press('Escape');
const opRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, opId);
check(
  opRecord.kind === 'opening' &&
    opRecord.props['@category'] === '1600' &&
    opRecord.references[0].kind === 'face' &&
    /^length:q0:/.test(opRecord.props['@host.along']) &&
    opRecord.props['@host.up'] === `length:q0:${900 * 6400}` &&
    opRecord.recipe.args.width === `length:q0:${1200 * 6400}`,
  "the opening Anna cuts is in Ben's browser: in the openings category, hosted on a named face of her wall, 1200 wide with its sill at 900",
);
const opDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] .body.opening`);
await ben.waitForFunction(opDrawn, opId);
await anna.waitForFunction(opDrawn, opId);
pass("and both browsers draw it where it opens through the wall");
if (process.env.STACK_GEOMETRY === 'kernel') {
  const opCut = (names) => names.some((n) => n.role === `tool(${opId}).head`);
  await until(async () => (await asAnna(`shape/${opWall}`)).built.result.shape?.names ?? [], opCut, 'the server cuts the wall for the opening');
  await ben.waitForFunction(
    ([wall, cut]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${cut}).head`),
    [opWall, opId],
  );
  pass("the opening cuts the wall, on the server and as Ben's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the wall's cut)");
}
await shot(ben, 'ben-opening');

// A floor of Anna's, above the building, drawn from the floor tool as in the floors section, with an
// opening in it from the floor opening tool: two corners inside the floor.
const opFloorTypeField = '#pv-side select[data-key="floor-type"]';
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor"]');
await anna.waitForSelector(`${opFloorTypeField} option[value="floor-concrete-150-screed-50"]`, { state: 'attached' });
await anna.locator(opFloorTypeField).selectOption({ label: 'Concrete 150, 50 screed' });
const opClicks = async (page, corners) => {
  for (const [x, y] of corners) {
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
};
const opFloorEdge = [[500, -2200], [5500, -2200], [5500, -400], [500, -400]];
await opClicks(anna, [...opFloorEdge, opFloorEdge[0]]);
await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
await anna.keyboard.press('Enter');
const opFloorOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'floor')?.el.id;
await ben.waitForFunction(opFloorOf);
const opFloor = await ben.evaluate(opFloorOf);
const opFloorDrawn = ([id, count]) => document.querySelector(`g.element[data-id="${id}"] path.floor[data-holes="${count}"]`);
const opFloorHoles = (page, count) => page.waitForFunction(opFloorDrawn, [opFloor, count]);
await anna.keyboard.press('Escape');
const opAreaShown = async () => (await asAnna(`parameters/${opFloor}`)).parameters.find((p) => p.id === 'floor.area')?.shown;
await until(opAreaShown, (shown) => shown === '9.00 m²', 'the server works out the area of the floor, 9 m2');
pass("Anna's floor, 5 m by 1.8 m, is in the plan with its area, 9.00 m²");

await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor-opening"]');
await anna.waitForSelector('#pv-side [data-opening-sketch="empty"]');
await opClicks(anna, [[1000, -2000], [2000, -1500]]);
const opFloorOpening = () => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'opening.floor')?.el.id;
await ben.waitForFunction(opFloorOpening);
await anna.keyboard.press('Escape');
await opFloorHoles(ben, 1);
await opFloorHoles(anna, 1);
await until(opAreaShown, (shown) => shown === '8.50 m²', 'the floor reads its area after the opening');
pass("Anna's opening in the floor is a hole in it in both browsers, and the floor's area is 8.50 m²");
await shot(anna, 'anna-floor-opening');

// Ben clicks off whatever he had and makes a shaft through the floor from the shaft tool; Anna has
// the floor picked, and her palette's area drops by exactly the shaft's 0.64 m².
const opFloorAt = await onPlan(anna, 4800, -1000);
await anna.mouse.click(opFloorAt.x, opFloorAt.y);
const opAreaIs = (shown) => document.querySelector('#pv-side [data-read-only="floor.area"]')?.textContent === shown;
await anna.waitForFunction(opAreaIs, '8.50 m²');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:shaft"]');
const opStartField = '#pv-side select[data-key="shaft-tool-level"]';
await ben.waitForSelector(`${opStartField} option[value="2"]`, { state: 'attached' });
check(
  (await ben.locator(opStartField).inputValue()) === '1' &&
    (await ben.locator('#pv-side select[data-key="shaft-tool-top"]').inputValue()) === '2',
  "the shaft tool offers the plan's level to start on and the level above to end on",
);
await ben.locator('#pv-side input[data-key="shaft-tool-offset"]').fill('-500 mm');
await ben.locator('#pv-side input[data-key="shaft-tool-offset"]').press('Enter');
await opClicks(ben, [[3500, -1900], [4300, -1100]]);
const opShaftOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'shaft')?.el.id;
await anna.waitForFunction(opShaftOf);
const opShaft = await anna.evaluate(opShaftOf);
await ben.keyboard.press('Escape');
const opShaftRecord = await anna.evaluate((id) => window.spare.elements.get(id).el, opShaft);
check(
  opShaftRecord.recipe.op === 'shaft' &&
    opShaftRecord.props['@category'] === '1600' &&
    opShaftRecord.props['@level'] === '1' &&
    opShaftRecord.props['@top.level'] === '2' &&
    opShaftRecord.props['@level.offset'] === `length:q0:${-500 * 6400}` &&
    opShaftRecord.references.length === 0,
  "the shaft Ben draws is in Anna's browser: tied to Level 1, 500 below it, and to Level 2, hosted on nothing",
);
await opFloorHoles(anna, 2);
await opFloorHoles(ben, 2);
pass("and both browsers draw the floor with the shaft's hole as well as the opening's");
await anna.waitForFunction(opAreaIs, '7.86 m²');
await until(opAreaShown, (shown) => shown === '7.86 m²', 'the server works out the floor after the shaft');
pass("the floor's area has dropped by exactly the shaft's 0.64 m², to 7.86 m², on the server and in Anna's palette");
await shot(anna, 'anna-shaft');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.cut_by?.shafts?.length === 1, opFloor);
pass("Ben's page builds the floor with the shaft the server says passes through it");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), opFloor);

// Anna picks the shaft and deletes it, and her undo puts it back.
const opPick = async (page, id, field) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-opening-properties="${id}"] ${field}`);
};
await opPick(anna, opShaft, 'select[data-key="shaft-level"]');
check(
  (await anna.locator('#pv-side input[data-key="shaft-w"]').inputValue()) === '800 mm' &&
    (await anna.locator('#pv-side input[data-key="shaft-top-offset"]').inputValue()) === '0 mm',
  "Anna's palette shows the shaft's size and where it starts and ends",
);
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), opShaft);
await opFloorHoles(ben, 1);
await until(opAreaShown, (shown) => shown === '8.50 m²', 'the floor is whole again without the shaft');
pass("Anna deletes the shaft, and Ben's browser draws the floor without its hole");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'shaft.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body.shaft`), opShaft);
await opFloorHoles(ben, 2);
await opFloorHoles(anna, 2);
await until(opAreaShown, (shown) => shown === '7.86 m²', 'her undo cuts the floor again');
pass("and her undo puts the shaft back, the floor cut again, in both browsers");
// The undo wrote the shaft, so it is Anna's for 30 s: Ben leaves it.
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person === 'anna', opShaft);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A position beside the wall's end is refused in words, under the field, and nothing changes.
await opPick(anna, opId, 'input[data-key="opening-along"]');
const opAlong = '#pv-side input[data-key="opening-along"]';
await anna.locator(opAlong).fill('4000 mm');
await anna.locator(opAlong).press('Enter');
await anna.waitForSelector(`#pv-side [data-problem="opening:${opId}"]`);
const opWords = await anna.locator(`#pv-side [data-problem="opening:${opId}"]`).textContent();
check(opWords === `opening ${opId}: it lies outside its wall: an opening is cut inside the wall that hosts it`, `the refusal reads: ${opWords}`);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.props['@host.along'], opId)) === opRecord.props['@host.along'],
  'and the opening is where it was',
);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), opId);

// Ben widens it from his palette once Anna has let go; Anna's browser draws the new width.
await opPick(ben, opId, 'input[data-key="opening-width"]');
const opWide = ben.locator('#pv-side input[data-key="opening-width"]');
check((await opWide.inputValue()) === '1200 mm', "Ben's palette shows the opening's width");
await opWide.fill('1500 mm');
await opWide.press('Enter');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.width === `length:q0:${1500 * 6400}`, opId);
pass("Ben changes its width to 1500 mm, and Anna's browser holds the new record");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims.has(id), opId);

// A fresh load agrees: the same records, the floor cut as before, nothing built differently.
const opFresh = await signIn('anna');
await opFresh.waitForFunction(opDrawn, opId);
await opFresh.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] .body.shaft`), opShaft);
await opFresh.waitForFunction(opFloorDrawn, [opFloor, 2]);
for (const id of [opId, opShaft]) {
  const here = await anna.evaluate((one) => window.spare.elements.get(one).hash, id);
  check(
    (await opFresh.evaluate((one) => window.spare.elements.get(one).hash, id)) === here,
    `a fresh load holds the record of ${id} as Anna's page does`,
  );
}
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben], ['the fresh load', opFresh]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the opening's and the shaft's included, matches the server's`);
}

console.log('\n   Rooms, found from the walls round a point');
// Covers: app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
// Anna places a room by a click inside the seed building's west half; Ben sees its tag and its area.
// After Anna lets go, Ben moves the wall on its west side and both see the area the server gives
// for the new loop; Ben deletes that wall and both see the room not enclosed, with no area; his undo
// puts the wall back and the room is enclosed again. Anna renames the room, picked in the plan, and
// a fresh load agrees. Anna touches only the room and Ben only the wall.
await toArchitecture(anna);
await toArchitecture(ben);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:room"]');
const roomNameField = '#pv-side input[data-key="room-tool-name"]';
const roomNumberField = '#pv-side input[data-key="room-tool-number"]';
await anna.waitForSelector(`${roomNumberField}[value="1"]`);
pass('the Room tool offers the next free number, 1, from the server');
await anna.locator(roomNameField).fill('Studio');
await anna.locator(roomNameField).press('Enter');
const roomClick = await onPlan(anna, 3000, 4000);
await anna.mouse.click(roomClick.x, roomClick.y);
const roomOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'room')?.el.id;
await ben.waitForFunction(roomOf);
const roomId = await ben.evaluate(roomOf);
const roomTag = (id, part) => `#pv-canvas g.room-tag[data-room-tag="${id}"] text.${part}`;
const roomTagIs = (page, part, text) =>
  page.waitForFunction(([selector, want]) => document.querySelector(selector)?.textContent === want, [roomTag(roomId, part), text]);
const roomArea = async (before) =>
  (
    await until(
      () => asAnna(`parameters/${roomId}`),
      (view) => {
        const shown = view.parameters?.find((p) => p.id === 'room.area')?.shown;
        return shown !== undefined && shown !== before;
      },
      'the server works out the room area',
    )
  ).parameters.find((p) => p.id === 'room.area').shown;
const roomFirst = await roomArea(null);
check(/^[0-9.]+ m²$/.test(roomFirst), `the server gives the room's area in the document's units, ${roomFirst}`);
await roomTagIs(ben, 'room-area', roomFirst);
await roomTagIs(ben, 'room-name', 'Studio');
await roomTagIs(ben, 'room-number', '1');
pass("Anna places a room with a click inside a loop of walls, and Ben's browser tags it with its name, number and area");
await roomTagIs(anna, 'room-area', roomFirst);
await ben.waitForSelector(`#pv-canvas g.element[data-id="${roomId}"] path.room-fill`);
await shot(ben, 'ben-room');

// Anna leaves the tool, picks the room she placed and lets go of it by clicking off.
await anna.keyboard.press('Escape');
const roomFirstPick = await onPlan(anna, 2000, 6000);
await anna.mouse.click(roomFirstPick.x, roomFirstPick.y);
await anna.waitForSelector('#pv-side input[data-key="room-name"]');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), roomId);
pass('Anna lets go of the room, and Ben sees it free');

// Ben drags the wall on the room's west side east; the loop is smaller.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await drag(ben, 'W-103', 25, 0);
await ben.mouse.up();
// The drag is many moves, each its own edit, and each gives the room a new area. The area the test
// reads is the last one, once the server has taken every move; read earlier it is one on the way.
await ben.waitForFunction(() => window.spare.pending.length === 0);
const roomMoved = await roomArea(roomFirst);
check(roomMoved !== roomFirst, `a wall of the room moved: the server gives a new area, ${roomMoved}`);
await roomTagIs(ben, 'room-area', roomMoved);
await roomTagIs(anna, 'room-area', roomMoved);
pass("Ben moves a wall of the room, and both browsers tag it with the server's new area");

// Ben deletes that wall: the loop is open, the room stays, with its state in words and no area.
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await ben.keyboard.press('Delete');
for (const page of [anna, ben]) {
  await roomTagIs(page, 'room-state', 'Not enclosed');
  check((await page.locator(`#pv-canvas g.room-tag[data-room-tag="${roomId}"] text.room-area`).count()) === 0, 'and shows no area');
}
const roomOpen = await until(
  () => asAnna(`filled/${roomId}`),
  (view) => view.room?.state === 'not enclosed',
  'the server says the room is not enclosed',
);
check(
  roomOpen.room.area === null || roomOpen.room.area === undefined,
  `Ben deletes the wall: the server says "${roomOpen.room.words}", and gives no area`,
);
await shot(anna, 'anna-room-not-enclosed');

// His undo puts the wall back, and the loop closes on the same area.
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await roomTagIs(ben, 'room-area', roomMoved);
await roomTagIs(anna, 'room-area', roomMoved);
pass("Ben's undo puts the wall back, and both browsers show the room enclosed again, as it was");

// Anna picks the room in the plan and renames it in the properties palette.
const roomPick = await onPlan(anna, 2000, 6000);
await anna.mouse.click(roomPick.x, roomPick.y);
const roomRename = '#pv-side input[data-key="room-name"]';
await anna.waitForSelector(roomRename);
await anna.waitForFunction(
  (want) => document.querySelector('#pv-side [data-read-only="room.area"]')?.textContent === want,
  roomMoved,
);
pass("Anna's palette shows its area read-only, the same as the server's");
await anna.locator(roomRename).fill('Studio A');
await anna.locator(roomRename).press('Enter');
await roomTagIs(ben, 'room-name', 'Studio A');
await roomTagIs(anna, 'room-name', 'Studio A');
pass("Anna renames the room, and Ben's browser tags it with the new name");

// A fresh load agrees.
const roomsFresh = await signIn('anna');
await roomsFresh.waitForFunction(
  ([selector, want]) => document.querySelector(selector)?.textContent === want,
  [roomTag(roomId, 'room-name'), 'Studio A'],
);
await roomsFresh.waitForFunction(
  ([selector, want]) => document.querySelector(selector)?.textContent === want,
  [roomTag(roomId, 'room-area'), roomMoved],
);
check(
  (await roomsFresh.locator(roomTag(roomId, 'room-number')).textContent()) === '1',
  'a fresh load tags the room with the same name, number and area',
);
await roomsFresh.context().close();
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the room's included, matches the server's`);
}


console.log('\n   Doors and windows in walls at any angle');
// Covers: app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/
//   app/pkg/ server/src/shapes.rs server/src/geometry.rs crates/construct-regen/src/regenerator.rs
//   crates/construct-regen/src/kernel.rs crates/construct-regen/src/kernel/
//   crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall at 30 degrees in clear ground below the building and puts a door in
// it with the door tool, and a window of the library with the family tool; Ben sees both standing
// in the wall, and moves the door along it, once Anna has let go, and flips the window to the other
// side of the wall. Both browsers hold the same records and every body each built, the wall's and
// the door's and the window's, is the server's: a page seats what is hosted in a wall at an angle
// as the server's regenerator does. Nobody changes what the other touched in the last 30 s
// without the other letting go first.
await roofHome(anna);
await roofHome(ben);
const angKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const angFromAt = await onPlan(anna, -2400, 8500);
const angToAt = await onPlan(anna, 500, 10150);
await anna.mouse.click(angFromAt.x, angFromAt.y);
await anna.keyboard.down('Shift');
await anna.mouse.click(angToAt.x, angToAt.y);
await anna.keyboard.up('Shift');
await shot(anna, 'anna-angled-wall-drawn');
const angWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(angWallOf, angKnown);
const angWall = await ben.evaluate(angWallOf, angKnown);
await anna.keyboard.press('Escape');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.recipe?.args?.layers, angWall);
const angLine = await ben.evaluate((id) => {
  const args = window.spare.elements.get(id).fill.recipe.args;
  const steps = (text) => Number(String(text).split(':').pop()) / 6400;
  const [sx, sy] = args.start.map(steps);
  const [ex, ey] = args.end.map(steps);
  return { sx, sy, dx: ex - sx, dy: ey - sy };
}, angWall);
const angDegrees = (Math.atan2(angLine.dy, angLine.dx) * 180) / Math.PI;
check(angDegrees > 29 && angDegrees < 31, `Anna's wall runs at ${angDegrees.toFixed(1)} degrees, along neither axis, and is in Ben's browser`);
const angLength = Math.hypot(angLine.dx, angLine.dy);
const angPoint = (along) => [angLine.sx + (angLine.dx * along) / angLength, angLine.sy + (angLine.dy * along) / angLength];

// Whether what is drawn for `id` stands in the wall's strip, as a page draws it: every corner of it
// (or, for a family, its middle) between the wall's two faces and along its length.
const angInside = (page, id, whole) =>
  page.evaluate(
    ([id, wall, whole]) => {
      const piece = window.spare.elements.get(wall);
      const args = piece.fill.recipe.args;
      const steps = (text) => Number(String(text).split(':').pop()) / 6400;
      const [sx, sy] = args.start.map(steps);
      const [ex, ey] = args.end.map(steps);
      const [dx, dy] = [ex - sx, ey - sy];
      const length = Math.hypot(dx, dy);
      const faces = [steps(args.layers[0].exterior), steps(args.layers.at(-1).interior)];
      const [low, high] = [Math.min(...faces), Math.max(...faces)];
      const points = document
        .querySelector(`g.element[data-id="${id}"] polygon.body`)
        .getAttribute('points')
        .trim()
        .split(/\s+/)
        .map((p) => p.split(',').map(Number));
      const middle = [points.reduce((n, p) => n + p[0], 0) / points.length, points.reduce((n, p) => n + p[1], 0) / points.length];
      return (whole ? points : [middle]).every(([x, y]) => {
        const [px, py] = [x - piece.el.placement.x - sx, y - piece.el.placement.y - sy];
        const along = (px * dx + py * dy) / length;
        const right = (px * dy - py * dx) / length;
        return along >= -2 && along <= length + 2 && right >= low - 2 && right <= high + 2;
      });
    },
    [id, angWall, whole],
  );

// The door tool: the click is the middle of the door. The tool finds the wall on Anna's page, as her
// page has built it from the server's filling (tools/architecture/opening.js, wallAt; wall.js,
// onWall: a wall at an angle is the line of its filled recipe), and a click before that places
// nothing: it says so in a notice. So her page, not only Ben's, holds the wall filled and built
// before she clicks (issue #1551).
const angBuilt = (id) => Boolean(window.spare.elements.get(id)?.fill?.recipe?.args?.layers && window.spare.elements.get(id).shape);
await anna.waitForFunction(angBuilt, angWall);
// Each hosted.place edit Anna's page makes from here, what the server said of it and the entry it
// came back as, for a wait below that times out (as the Dimensions section follows her walls).
await anna.evaluate(() => {
  const places = new Map();
  const sockets = [];
  const hear = (event) => {
    const message = JSON.parse(event.data);
    const place = places.get(message.t === 'entry' ? message.entry.counter : message.counter);
    if (!place || (message.t === 'entry' && message.entry.client !== window.spare.client)) return;
    if (message.t === 'ack') place.ack = message.seq;
    else if (message.t === 'rejected') place.refused = message.reason;
    else if (message.t === 'entry') place.entry = message.entry.failed ? `#${message.entry.seq}, turned back: ${message.entry.failed}` : `#${message.entry.seq}`;
  };
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'hosted.place') {
      const place = places.get(message.counter) ?? { element: message.args.element, sent: 0 };
      place.sent += 1;
      places.set(message.counter, place);
    }
    if (!sockets.includes(this)) {
      sockets.push(this);
      this.addEventListener('message', hear);
    }
    return send.call(this, data);
  };
  window.angPlaces = {
    places,
    done: () => {
      WebSocket.prototype.send = send;
      for (const socket of sockets) socket.removeEventListener('message', hear);
    },
  };
});
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
const angDoorClick = await onPlan(anna, ...angPoint(angLength * 0.15));
// What is under the click, as her page has it when the click comes.
const angUnder = await anna.evaluate(([x, y]) => {
  const at = document.elementFromPoint(x, y);
  const control = at?.closest('button,[data-act]');
  if (at?.closest('#pv-canvas')) return 'the plan';
  return control ? `${control.tagName.toLowerCase()}[data-act=${control.dataset.act}]` : at?.id || at?.tagName || 'nothing';
}, [angDoorClick.x, angDoorClick.y]);
await anna.mouse.click(angDoorClick.x, angDoorClick.y);
const angDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
// Where Anna's door stands when Ben's page does not hold it: her page's notice, each hosted.place
// edit it made (one made while the page was not connected waits in window.spare.pending and never
// reaches the socket) and what came of it, and the wall as her page holds it.
const angDoorStanding = (wall) => {
  const places = [...window.angPlaces.places.values()];
  for (const edit of window.spare.pending) {
    if (edit.cmd === 'hosted.place' && !places.some((place) => place.element === edit.args.element)) places.push({ element: edit.args.element, sent: 0 });
  }
  const words = places.map((place) => {
    const parts = [place.sent === 0 ? 'not sent' : place.sent > 1 ? `sent ${place.sent} times` : 'sent'];
    if (window.spare.pending.some((edit) => edit.args?.element === place.element)) parts.push('still pending on the page');
    if (place.refused) parts.push(`turned back: ${place.refused}`);
    else if (place.sent) parts.push(place.ack ? `acknowledged as #${place.ack}` : 'not acknowledged');
    if (place.entry) parts.push(`its entry ${place.entry} came`);
    else if (place.sent) parts.push('no entry came');
    parts.push(window.spare.elements.has(place.element) ? 'held on the page' : 'not held on the page');
    return `${place.element}: ${parts.join(', ')}`;
  });
  const piece = window.spare.elements.get(wall);
  const held = piece ? `holds ${wall}, ${piece.fill?.recipe?.args?.layers ? 'filled with layers' : 'not filled with layers'}, ${piece.shape ? 'built' : 'not built'}` : `does not hold ${wall}`;
  const made = places.length ? `made ${places.length === 1 ? 'one hosted.place edit' : `${places.length} hosted.place edits`}: ${words.join('; ')}` : 'made no hosted.place edit';
  return `Anna's page says "${document.getElementById('toast-m')?.textContent ?? ''}", ${made}, and ${held}`;
};
await ben.waitForFunction(angDoorOn, angWall).catch(async (error) => {
  const standing = await anna.evaluate(angDoorStanding, angWall).catch(() => 'where the door stands could not be read');
  throw new Error(`FAILED: Ben's page holds no door in Anna's angled wall (${error.message.split('\n')[0]}). Under her click was ${angUnder}. ${standing}`);
});
await anna.evaluate(() => window.angPlaces.done());
const angDoor = await ben.evaluate(angDoorOn, angWall);
await anna.keyboard.press('Escape');
const angDoorDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`);
await ben.waitForFunction(angDoorDrawn, angDoor);
await anna.waitForFunction(angDoorDrawn, angDoor);
const angAlong = (page, id) => page.evaluate((i) => window.spare.elements.get(i).el.props['@host.along'], id);
const angAlongBefore = await angAlong(ben, angDoor);
check(/^length:q0:/.test(angAlongBefore), "Anna's door is in Ben's browser, hosted on a named face of the angled wall at an offset along it");
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check(await angInside(page, angDoor, true), `the door stands in its wall, every corner of it, in ${name}'s plan`);
}

// The family tool: a window of the library, clicked toward the wall's far end.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
await anna.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
await anna.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Fixed window' });
await anna.waitForSelector('#pv-side select[data-key="family-type"]');
await anna.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '1200 x 1200' });
const angWindowClick = await onPlan(anna, ...angPoint(angLength * 0.8));
await anna.mouse.click(angWindowClick.x, angWindowClick.y);
const angWindowOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(angWindowOn, angWall);
const angWindow = await ben.evaluate(angWindowOn, angWall);
await anna.keyboard.press('Escape');
const angParts = ([id]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await ben.waitForFunction(angParts, [angWindow]);
await anna.waitForFunction(angParts, [angWindow]);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check(await angInside(page, angWindow, false), `the window stands in its wall, frame and glass, in ${name}'s plan`);
}

// The body each page built for each of the three is the server's, once the server has built it.
const angBodiesMatch = async (label) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    for (const id of [angWall, angDoor, angWindow]) {
      await until(
        async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await page.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
        ([server, here]) => Boolean(server) && server === here,
        `${name}'s page builds ${id} as the server does ${label}`,
      );
    }
  }
  pass(`the wall's, the door's and the window's bodies are the server's in both browsers ${label}`);
};
await angBodiesMatch('where they were placed');
await shot(anna, 'anna-angled-wall');

// Ben moves the door along the wall, 800 mm toward its far end, once Anna holds nothing.
await ben.waitForFunction((id) => !window.spare.claims.has(id), angDoor);
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const angTailAt = await onPlan(ben, ...angPoint(1000));
const angHeadAt = await onPlan(ben, ...angPoint(1800));
await drag(ben, angDoor, angHeadAt.x - angTailAt.x, angHeadAt.y - angTailAt.y);
await ben.mouse.up();
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.props['@host.along'] !== before, [angDoor, angAlongBefore]);
const angAlongAfter = await angAlong(anna, angDoor);
const angMoved = (Number(angAlongAfter.split(':').pop()) - Number(angAlongBefore.split(':').pop())) / 6400;
check(Math.abs(angMoved - 800) <= 100, `Ben moves the door ${angMoved} mm along the wall, and Anna's page holds it`);
await ben.waitForFunction(([id, along]) => window.spare.elements.get(id).el.props['@host.along'] === along, [angDoor, angAlongAfter]);
await angBodiesMatch('after the move'); // each page has built the door where it now is, as the server did
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(angDoorDrawn, angDoor);
  check(await angInside(page, angDoor, true), `the moved door still stands in its wall, in ${name}'s plan`);
}
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await angBodiesMatch('after the door moved');

// Ben flips the window to the other side of the wall, after Anna has let go of it.
await ben.waitForFunction((id) => !window.spare.claims.has(id), angWindow);
await famPick(ben, angWindow);
const angFaceBefore = await ben.evaluate((id) => window.spare.elements.get(id).el.references[0].name, angWindow);
await ben.click('#pv-side [data-act="stackfamilyflip"]');
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.references[0].name !== before, [angWindow, angFaceBefore]);
pass("Ben flips the window to the wall's other side, and Anna's page holds it");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(angParts, [angWindow]);
  check(await angInside(page, angWindow, false), `the flipped window still stands in its wall, in ${name}'s plan`);
}
await angBodiesMatch('after the window flipped');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length > 0) console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the angled wall's, door's and window's included, matches the server's`);
}
await shot(ben, 'ben-angled-wall');

// A fresh load agrees: the same door and window, seated as the server seats them.
const angFresh = await signIn('anna');
await angFresh.waitForFunction(angParts, [angWindow]);
await angFresh.waitForFunction(angDoorDrawn, angDoor);
for (const id of [angWall, angDoor, angWindow]) {
  await until(
    async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await angFresh.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
    ([server, here]) => Boolean(server) && server === here,
    `a fresh load builds ${id} as the server does`,
  );
}
await angFresh.waitForTimeout(1500);
const angFreshMismatched = await angFresh.evaluate(() => window.spare.mismatches);
if (angFreshMismatched.length) console.log(`      bodies that differ on the fresh load's page: ${JSON.stringify(angFreshMismatched).slice(0, 4000)}`);
check(angFreshMismatched.length === 0, "a fresh load's bodies, the angled wall's included, match the server's");
pass('a fresh load builds the angled wall, its door and its window as the server does');


console.log('\n   Graphics rules, in a view');
// Covers: app/tools/project/graphics.js app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/ app/core/undo.js crates/construct-api/src/cloud/undo.rs
// Anna opens Level 1's plan and its Graphics from the view's line in the browser. She gives what
// walls cut a heavier pen, a colour, another fill in another colour and halftone: Ben's page and
// hers both read the rule, and on a server with the geometry kernel both draw the plan with it. A
// value the server refuses (transparency over 100) is turned back in its words beside the
// controls. She hides what walls cut and the drawing goes in both; she clears the rule and it
// comes back as it was; her undo puts the hiding back, then the rule; her redo clears it again.
const gfxView = 'VP-1';
const gfxWall = '#pv-canvas g.drawn line[data-element="W-101"]';
const gfxHatch = '#pv-canvas g.drawn path[data-material]';
const gfxDialog = '#stack-manage';
const gfxControl = (key) => `${gfxDialog} [data-key="${key}"]`;
const gfxRow = `${gfxDialog} [data-gfx-rule="100"]`;
const gfxCut = (page) =>
  page.evaluate(
    (url) => fetch(url).then((r) => r.json()).then((l) => l.rules.find((r) => r.category === 100)?.cut ?? null),
    `${model}/views/${gfxView}/graphics`,
  );
// Waits until the server's list of rules says what the call names: 'none' (no rule for walls), 'hidden'
// or 'ruled' (shown, in the colour set below).
const gfxWait = (page, what) =>
  page.waitForFunction(
    async ([url, want]) => {
      const list = await fetch(url).then((r) => r.json());
      const cut = list.rules.find((r) => r.category === 100)?.cut ?? null;
      if (want === 'none') return cut === null;
      if (want === 'hidden') return cut !== null && cut.shown === false;
      return cut !== null && cut.shown === true && cut.colour.join() === '200,16,32';
    },
    [`${model}/views/${gfxView}/graphics`, what],
    { polling: 250 },
  );
await anna.click(viewLeaf('Level 1 plan'));
await ben.click(viewLeaf('Level 1 plan'));
let gfxPlain = null;
let gfxHatches = 0;
if (withKernel) {
  await anna.waitForSelector(gfxWall, { state: 'attached' });
  await ben.waitForSelector(gfxWall, { state: 'attached' });
  gfxPlain = await anna.locator(gfxWall).first().getAttribute('stroke-width');
  await anna.waitForSelector(gfxHatch, { state: 'attached' });
  gfxHatches = await anna.locator(gfxHatch).count();
}
await anna.click('#browser [data-act="stackviewgraphics"]');
await anna.waitForSelector(gfxControl('gfx-category'));
check(
  (await anna.locator(`${gfxDialog} [data-gfx-none]`).count()) === 1,
  'a view with no rules lists none, and says every category looks as the project says',
);
await anna.locator(gfxControl('gfx-category')).selectOption('100');
await anna.waitForSelector(`${gfxDialog} [data-gfx-origin="project"]`);
const gfxHeaviest = await anna.locator(`${gfxControl('gfx-pen')} option`).last().getAttribute('value');
await anna.locator(gfxControl('gfx-pen')).selectOption(gfxHeaviest);
await anna.waitForSelector(`${gfxRow}:has-text("pen ${gfxHeaviest}")`);
await anna.waitForSelector(`${gfxDialog} [data-gfx-origin="category"]`);
await anna.locator(gfxControl('gfx-colour')).fill('#c81020');
await anna.waitForSelector(`${gfxRow}:has-text("#c81020")`);
await anna.locator(gfxControl('gfx-fill')).selectOption('earth');
await anna.waitForSelector(`${gfxRow}:has-text("earth fill")`);
await anna.locator(gfxControl('gfx-fill-colour')).fill('#0a5a14');
await anna.waitForSelector(`${gfxRow}:has-text("#0a5a14")`);
await anna.locator(gfxControl('gfx-halftone')).check();
await anna.waitForSelector(`${gfxRow}:has-text("halftone")`);
await gfxWait(ben, 'ruled');
check(
  (await gfxCut(ben)).pen === Number(gfxHeaviest) && (await gfxCut(ben)).fill.pattern === 'earth',
  "walls cut in the heaviest pen with another fill: Ben's page reads the rule Anna set",
);
if (withKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${gfxWall}[stroke="#c81020"][opacity="0.5"]`, { state: 'attached' });
    await page.waitForSelector(`${gfxHatch}[stroke="#0a5a14"][opacity="0.5"]`, { state: 'attached' });
  }
  const heavy = await ben.locator(gfxWall).first().getAttribute('stroke-width');
  check(Number(heavy) > Number(gfxPlain), "the plan is drawn in both browsers with the heavier pen, the colour, the fill and halftone");
}
await shot(anna, 'anna-graphics-rule');

// A value the server refuses is turned back in its words, and the rule stays as it was.
await anna.locator(gfxControl('gfx-transparency')).fill('150');
await anna.locator(gfxControl('gfx-transparency')).press('Enter');
await anna.waitForSelector(`${gfxDialog} [data-problem="graphics:100:cut"]`);
const gfxWords = await anna.locator(`${gfxDialog} [data-problem="graphics:100:cut"]`).textContent();
check(/Transparency is a percentage from 0 to 100, not 150/.test(gfxWords), `the refusal reads: ${gfxWords}`);
check((await gfxCut(ben)).transparency === 0, 'and the rule is as it was');

// Hiding what walls cut takes the drawing away in both browsers.
await anna.locator(gfxControl('gfx-shown')).uncheck();
await anna.waitForSelector(`${gfxRow}:has-text("hidden")`);
await gfxWait(ben, 'hidden');
if (withKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(gfxWall, { state: 'detached' });
    await page.waitForFunction(([sel, n]) => document.querySelectorAll(sel).length < n, [gfxHatch, gfxHatches]);
  }
  pass('walls hidden: no cut edge and no hatch of them is drawn, in either browser (the doors still are)');
} else {
  pass("walls hidden: Ben's page reads the rule");
}

// Clearing the rule gives the first drawing back.
await anna.click(gfxControl('gfx-clear'));
await anna.waitForSelector(`${gfxDialog} [data-gfx-none]`);
await gfxWait(ben, 'none');
if (withKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${gfxWall}:not([stroke="#c81020"])`, { state: 'attached' });
    await page.waitForFunction(([sel, n]) => document.querySelectorAll(sel).length === n, [gfxHatch, gfxHatches]);
    check(
      (await page.locator(gfxWall).first().getAttribute('stroke-width')) === gfxPlain &&
        (await page.locator(`${gfxWall}[stroke="#c81020"]`).count()) === 0,
      'the rule cleared, the plan is drawn as it was before it',
    );
  }
} else {
  pass("the rule cleared, Ben's page lists none");
}

// Her undo is her own: first the clear (the hiding is back), then the hiding (the rule is shown).
await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await anna.waitForSelector('#dlg', { state: 'hidden' });
await anna.click('#qat [data-act="stackundo"]');
await gfxWait(ben, 'hidden');
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(gfxWall, { state: 'detached' });
}
pass('her undo puts the hiding back, and Ben follows');
await anna.click('#qat [data-act="stackundo"]');
await gfxWait(ben, 'ruled');
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${gfxWall}[stroke="#c81020"]`, { state: 'attached' });
}
pass('her next undo shows the walls again in the rule, and Ben follows');
await anna.click('#qat [data-act="stackredo"]');
await gfxWait(ben, 'hidden');
await anna.click('#qat [data-act="stackredo"]');
await gfxWait(ben, 'none');
if (withKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${gfxWall}:not([stroke="#c81020"])`, { state: 'attached' });
  }
}
pass('her redos hide the walls and clear the rule again, and the plan is as it was in both browsers');
console.log('\n   Floors, sloped and with slab edges');
// Covers: app/tools/architecture/floor.js crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs app/tools/annotate/slope.js app/core/undo.js
//   crates/construct-api/src/cloud/undo.rs
// Anna draws two floors south of the building, of the 200 mm concrete type. She picks the first,
// types its two heights, draws its slope arrow in the plan with two clicks, and both browsers draw
// the arrow with its heights and hold the floor's body as the server built it (40 mm lower at one
// end, its 200 mm measured square to the 1 in 75 slope: 200 mm x sqrt(1 + 1/5625), rounded once to
// 1,280,114 steps, so its low end 240.0178 mm down, boxed to -241 mm and shown to the document's
// whole millimetres as -240 mm); the
// server's read-only rows give its lowest and highest points and its top area. Ben picks
// the second, chooses a downturn and clicks one of its sides: both browsers draw the slab edge, and
// the rows give its length and volume. Ben then tries a slope on that floor, and the server's words
// say why not. Her undo and redo of the slope, and his remove and undo of the edge, are seen in
// both browsers. Each lets go of the other's floor, and each deletes their own, so the plan ends as
// it began.
await floorHome(anna);
await floorHome(ben);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor"]');
await anna.locator(floorTypeField).selectOption({ label: 'Concrete 200' });
await anna.waitForSelector('#pv-side [data-floor-layers="floor-concrete-200"]');
const slFloorA = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
const slFloorB = [[11000, -2300], [13000, -2300], [13000, -500], [11000, -500]];
const slFloorWith = (page, x) =>
  page.evaluate(
    (steps) =>
      [...window.spare.elements.values()].find(
        (p) => p.el.kind === 'floor' && p.el.recipe.args.boundary?.sketch?.points?.[0]?.x === steps,
      )?.el.id,
    x * 6400,
  );
for (const corners of [slFloorA, slFloorB]) {
  await floorClicks(anna, [...corners, corners[0]]);
  await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
  await anna.keyboard.press('Enter');
  await anna.waitForSelector('#pv-side [data-floor-sketch="empty"]');
}
// Ben's page can build the second floor before the first: wait until it holds both, then read them.
await ben.waitForFunction(
  (xs) =>
    xs.every((x) =>
      [...window.spare.elements.values()].some((p) => p.el.kind === 'floor' && p.el.recipe.args.boundary?.sketch?.points?.[0]?.x === x),
    ),
  [7000 * 6400, 11000 * 6400],
);
const slIdA = await slFloorWith(ben, 7000);
const slIdB = await slFloorWith(ben, 11000);
check(slIdA && slIdB && slIdA !== slIdB, 'Anna draws two plain floors, and Ben has both');
await anna.keyboard.press('Escape');

// The first floor: heights typed, the arrow drawn with two clicks.
// A page draws a floor once it has fetched and built it, which can be after the other person's page
// has it: wait until this page's plan shows the floor, as a person would, then click on it.
const slDrawn = (page, id) => page.waitForSelector(`g.element[data-id="${id}"] path.body.floor`, { state: 'attached' });
const slPick = async (page, id, x, y) => {
  await slDrawn(page, id);
  const at = await onPlan(page, x, y);
  const clicked = Date.now();
  await page.mouse.click(at.x, at.y);
  try {
    await page.waitForSelector(`#pv-side [data-floor-slope-part]`);
  } catch (error) {
    // Say what the page did between the click and the wait giving up (diagnostics only).
    const seen = await page.evaluate(
      ([who, from, px, py]) => ({
        under: (() => {
          const hit = document.elementFromPoint(px, py);
          return hit ? `${hit.tagName}.${hit.getAttribute('class') ?? ''} in ${hit.closest('[data-id]')?.dataset.id ?? 'nothing'}` : 'nothing';
        })(),
        selectedBody: document.querySelectorAll('g.element path.body.sel').length,
        hasShape: Boolean(window.spare.elements.get(who)?.shape),
        stale: Boolean(window.spare.elements.get(who)?.stale),
        claim: window.spare.claims.get(who)?.person ?? null,
        side: document.querySelector('#pv-side')?.innerText.slice(0, 160),
        busy: window.spare.busyIn(from, Date.now()),
      }),
      [id, clicked, at.x, at.y],
    );
    console.log(`      pick of ${id} at ${at.x},${at.y} found no slope part: ${JSON.stringify(seen)}`);
    throw error;
  }
  await page.waitForFunction((who) => window.spare.claims.get(who)?.person === window.spare.me.person.id, id);
};
await slPick(anna, slIdA, 8500, -1400);
await anna.locator('#pv-side input[data-key="floor-slope-atTail"]').fill('0 mm');
await anna.locator('#pv-side input[data-key="floor-slope-atHead"]').fill('-40 mm');
await anna.locator('#pv-side input[data-key="floor-slope-atHead"]').press('Enter');
await anna.click('#pv-side [data-key="floor-slope-pick"]');
await anna.waitForSelector('#pv-side [data-floor-pick="tail"]');
const slTail = await onPlan(anna, 7000, -1400);
await anna.mouse.click(slTail.x, slTail.y);
await anna.waitForSelector('#pv-side [data-floor-pick="head"]');
const slHead = await onPlan(anna, 10000, -1400);
await anna.mouse.click(slHead.x, slHead.y);
const slArrow = (id) => `g.element[data-id="${id}"] [data-floor-slope="${id}"]`;
const slBodyLow = (id) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === -241 && window.spare.elements.get(id).shape.bounds.max[2] === 0;
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(slArrow(slIdA));
  await page.waitForFunction(slBodyLow, slIdA);
  const heights = await page.locator(`${slArrow(slIdA)} text`).allTextContents();
  check(heights.join('|') === '0 mm|-40 mm', `${who}'s plan draws the slope arrow with its two heights, ${heights.join(' and ')}`);
}
pass("Anna's slope arrow is drawn in both plans, and both browsers hold the body 240.0178 mm deep at its low end, boxed to 241 mm");
const slAsBen = (path) => ben.evaluate((url) => fetch(url).then((r) => r.json()), `${model}/${path}`);
const slRead = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
const slRowsA = await until(
  () => slAsBen(`parameters/${slIdA}`),
  (view) => slRead(view, 'floor.lowest') !== undefined,
  'the server works out the slope',
);
check(
  slRead(slRowsA, 'floor.lowest') === '-240 mm' && slRead(slRowsA, 'floor.highest') === '0 mm' && /^5\.40 m²$/.test(slRead(slRowsA, 'floor.top-area')),
  `the server gives the floor's lowest and highest points and its sloped top area, ${slRead(slRowsA, 'floor.lowest')}, ${slRead(slRowsA, 'floor.highest')} and ${slRead(slRowsA, 'floor.top-area')}`,
);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="floor.lowest"]')?.textContent === '-240 mm');
check(
  (await anna.locator('#pv-side [data-floor-slope-now]').textContent()) === '0 mm to -40 mm',
  "Anna's palette says what the slope is, read from the record",
);
await shot(anna, 'anna-floor-slope');

// The second floor: a downturn on one side, picked in the plan.
const slAtBen = async (x, y) => onPlan(ben, x, y);
await slPick(ben, slIdB, 12000, -1400);
await ben.locator('#pv-side select[data-key="floor-edge-kind"]').selectOption('downturn');
await ben.locator('#pv-side input[data-key="floor-edge-width"]').fill('300 mm');
await ben.locator('#pv-side input[data-key="floor-edge-depth"]').fill('400 mm');
await ben.locator('#pv-side input[data-key="floor-edge-depth"]').press('Enter');
await ben.click('#pv-side [data-key="floor-edge-pick"]');
await ben.waitForSelector('#pv-side [data-floor-pick="edge"]');
// A side is a line with no height, which the page never counts as visible: wait for it to be drawn,
// then click where the plan puts its middle.
await ben.waitForSelector('#pv-canvas line[data-floor-edge="o0"]', { state: 'attached' });
const slSide = await onPlan(ben, 12000, -2300);
await ben.mouse.click(slSide.x, slSide.y);
const slEdgeDrawn = (id) => `g.element[data-id="${id}"] path[data-slab-edge="o0"][data-kind="downturn"]`;
await ben.waitForSelector('#pv-side [data-slab-edge-row="o0"]');
await anna.waitForSelector(slEdgeDrawn(slIdB));
await ben.waitForSelector(slEdgeDrawn(slIdB));
await anna.waitForFunction((id) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === -600, slIdB);
pass("Ben's downturn on the floor's first side is drawn in both plans, and the body goes 400 mm deeper");
const slRowsB = await until(
  () => slAsBen(`parameters/${slIdB}`),
  (view) => slRead(view, 'floor.edge-o0.length') !== undefined,
  'the server works out the slab edge',
);
check(
  slRead(slRowsB, 'floor.edge-o0.length') === '2000 mm' && slRead(slRowsB, 'floor.edge-o0.volume') === '0.24 m³',
  `the server gives the slab edge's length and volume, ${slRead(slRowsB, 'floor.edge-o0.length')} and ${slRead(slRowsB, 'floor.edge-o0.volume')}`,
);
await ben.waitForFunction(() => document.querySelector('#pv-side [data-read-only="floor.edge-o0.length"]')?.textContent === '2000 mm');
pass("and Ben's palette shows them beside the floor's");
await shot(ben, 'ben-floor-edge');

// A slope on a floor with slab edges: refused in the server's words, and nothing changes.
await ben.click('#pv-side [data-key="floor-slope-pick"]');
await ben.waitForSelector('#pv-side [data-floor-pick="tail"]');
const slBadTail = await slAtBen(11500, -1400);
await ben.mouse.click(slBadTail.x, slBadTail.y);
await ben.waitForSelector('#pv-side [data-floor-pick="head"]');
const slBadHead = await slAtBen(12500, -1400);
await ben.mouse.click(slBadHead.x, slBadHead.y);
await ben.waitForSelector('#pv-side [data-problem="floor-slope"]');
const slRefusal = await ben.locator('#pv-side [data-problem="floor-slope"]').textContent();
check(
  slRefusal === `${slIdB}'s slope: a floor cannot have both a slope and slab edges yet: slab edges under a sloped floor are not built`,
  `a slope on the floor with a slab edge is turned back in the server's words: ${slRefusal}`,
);
check(
  (await ben.evaluate((id) => window.spare.elements.get(id).el.recipe.args.slope, slIdB)) === undefined,
  'and the floor has no slope',
);
await ben.keyboard.press('Escape');

// Her undo and redo of the slope.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.slope');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => !window.spare.elements.get(id)?.el.recipe.args.slope && !document.querySelector(`g.element[data-id="${id}"] [data-floor-slope]`), slIdA);
}
pass("Anna's undo takes the slope off, in both browsers");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForSelector(slArrow(slIdA));
pass('and her redo puts the arrow back, in both browsers');

// His remove of the slab edge, and his undo of it.
await ben.click('#pv-side [data-key="floor-edge-remove-o0"]');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"] path[data-slab-edge]`), slIdB);
await ben.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.edge.remove');
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForSelector(slEdgeDrawn(slIdB));
pass("Ben removes the slab edge and undoes that, and Anna's plan follows both");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
  check(mismatched.length === 0, `every body ${name}'s page built, the shaped floors included, matches the server's`);
}

// Each deletes their own floor; the plan ends as it began.
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), slIdA);
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), slIdB);
pass('each deletes their own floor, and both are gone from both plans');

console.log('\n   Warnings, listed from the server');
// Covers: app/tools/project/warnings.js crates/construct-warnings/ crates/construct-api/src/cloud/warnings.rs
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/room.js crates/construct-rooms/
//   crates/construct-spatial/ crates/construct-api/src/cloud/rooms.rs
//   crates/construct-api/src/cloud/spaces.rs crates/construct-regen/src/rooms.rs
//   crates/construct-regen/src/room_plan.rs app/core/undo.js crates/construct-api/src/cloud/undo.rs
// The page keeps no rules: the count in the status bar and the list in the project browser are what
// the server's /warnings gives, read again after every entry of the log. On the sound model both
// browsers say there are none; Ben deletes the wall on the room's west side, so the room is not
// enclosed and both browsers list it with the server's own sentence; Anna chooses it and the room is
// selected. Ben draws a wall over the gap and both lists are empty again; his undo and redo bring the
// warning back and take it away. Then Ben draws two walls along one line, so they overlap and the
// other kind appears, naming both; his deleting one clears it, and undo and redo bring it back and
// away. Anna only reads and chooses; Ben changes everything, so no claim of one is in the other's way.
// Both browsers go back to the architecture plan of Level 1, as the Rooms section left it.
for (const page of [anna, ben]) {
  await toArchitecture(page);
  await page.click('#browser [data-act="view"][data-a="l1"]');
}
const warnCount = (page, n) =>
  page.waitForFunction((want) => document.querySelector('#st-warnings')?.dataset.count === want, String(n));
const warnRowsAre = (page, kind, n) =>
  page.waitForFunction(
    ([selector, want]) => document.querySelectorAll(selector).length === want,
    [`#browser [data-warning][data-kind="${kind}"]`, n],
  );
const warnEmptyWords = (page) =>
  page.waitForFunction(() =>
    document.querySelector('#browser [data-warnings-empty]')?.textContent.startsWith('No warnings'),
  );
const serverWarnings = async () => (await asAnna('warnings')).warnings;
const severityWords = (word) => word.charAt(0).toUpperCase() + word.slice(1);

for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await warnCount(page, 0);
  await warnEmptyWords(page);
  check(
    (await page.locator('#st-warnings').textContent()).includes('No warnings'),
    `${name}'s status bar says there are no warnings, and the list says so in words`,
  );
}
check((await serverWarnings()).length === 0, 'the server lists none for the sound model, so the page shows the server');
await anna.locator('#st-warnings').click();
check(
  await anna.locator('#browser details[data-k="Warnings"]').evaluate((d) => d.open),
  'the count in the status bar opens the list',
);

// Ben deletes the wall on the room's west side: the loop is open.
const gap = await ben.evaluate(() => {
  const at = document.querySelector('#pv-canvas g.element[data-id="W-103"] .body').getBBox();
  return { x: at.x, y: at.y, width: at.width, height: at.height };
});
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const westWall = await box(ben, 'W-103');
await ben.mouse.click(westWall.x + westWall.width / 2, westWall.y + westWall.height / 2);
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await ben.keyboard.press('Delete');
for (const page of [anna, ben]) {
  await warnCount(page, 1);
  await warnRowsAre(page, 'room.not_enclosed', 1);
}
const [open] = await serverWarnings();
check(
  open.kind === 'room.not_enclosed' && open.elements.length === 1 && open.elements[0] === roomId,
  "Ben deletes the room's west wall: the server lists the room as not enclosed",
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const row = page.locator(`#browser [data-warning="${open.identity}"]`);
  check(
    (await row.getAttribute('data-severity')) === open.severity &&
      (await row.locator('.leaf').textContent()) === `${severityWords(open.severity)}: ${open.words}`,
    `${name}'s list shows it with how serious it is and the server's own sentence`,
  );
  check((await page.locator('#st-warnings').textContent()).includes('1 warning'), `and ${name}'s count reads 1 warning`);
}
await shot(anna, 'anna-warning-room');

// Anna chooses the warning: the room is selected, and she lets go of it by clicking off.
await anna.locator(`#browser [data-warning="${open.identity}"] .leaf`).click();
await anna.waitForSelector('#pv-side input[data-key="room-name"]');
check(
  (await anna.locator('#pv-side input[data-key="room-name"]').inputValue()) === 'Studio A',
  "Anna chooses the warning and the room it names is selected, in the plan's properties",
);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Ben draws a wall where the deleted one stood, a little past each end, and the loop is closed.
const warnWallAt = async (page, from, to) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await page.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
  const a = await onPlan(page, from[0], from[1]);
  const b = await onPlan(page, to[0], to[1]);
  await page.mouse.click(a.x, a.y);
  await page.mouse.click(b.x, b.y);
  await page.keyboard.press('Escape');
};
const lengthwiseY = gap.height > gap.width;
const middle = lengthwiseY ? gap.x + gap.width / 2 : gap.y + gap.height / 2;
const past = 40;
const closeFrom = lengthwiseY ? [middle, gap.y - past] : [gap.x - past, middle];
const closeTo = lengthwiseY ? [middle, gap.y + gap.height + past] : [gap.x + gap.width + past, middle];
await warnWallAt(ben, closeFrom, closeTo);
for (const page of [anna, ben]) {
  await warnCount(page, 0);
  await warnEmptyWords(page);
}
check((await serverWarnings()).length === 0, "Ben draws a wall across the gap: both lists are empty and so is the server's");
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'wall.draw');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await warnCount(page, 1);
check((await serverWarnings()).length === 1, "Ben's undo takes the wall away: the warning is back in both browsers");
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await warnCount(page, 0);
check((await serverWarnings()).length === 0, 'his redo puts the wall back: the warning is gone from both');

// Two walls along one line: the other kind, naming both.
const warnWalls = (page) =>
  page.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered').map((p) => p.el.id));
const warnBefore = await warnWalls(ben);
const newWallAfter = async (known) => {
  for (let tries = 0; tries < 100; tries += 1) {
    const found = (await warnWalls(ben)).find((id) => !known.includes(id));
    if (found) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error('FAILED: the wall Ben drew never came');
};
await warnWallAt(ben, [6000, 9750], [9000, 9750]);
const warnFirst = await newWallAfter(warnBefore);
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${warnFirst}"]`);
for (const page of [anna, ben]) await warnCount(page, 0);
pass('one new wall alone gives no warning');
await warnWallAt(ben, [7500, 9750], [10500, 9750]);
const warnSecond = await newWallAfter([...warnBefore, warnFirst]);
for (const page of [anna, ben]) {
  await warnCount(page, 1);
  await warnRowsAre(page, 'wall.overlap', 1);
}
const [overlap] = await serverWarnings();
check(
  overlap.kind === 'wall.overlap' && [...overlap.elements].sort().join() === [warnFirst, warnSecond].sort().join(),
  'Ben draws a second wall over the first: the server lists the two as overlapping',
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const row = page.locator(`#browser [data-warning="${overlap.identity}"]`);
  check(
    (await row.locator('.leaf').textContent()) === `${severityWords(overlap.severity)}: ${overlap.words}` &&
      (await row.locator('.stack-warning-at [data-act="stackwarning"]').count()) === 2,
    `${name}'s list shows its sentence and offers each of the two walls`,
  );
}
await anna
  .locator(`#browser [data-warning="${overlap.identity}"] [data-act="stackwarning"][data-a="${overlap.elements[1]}"]`)
  .click();
await anna.waitForSelector(`#pv-canvas g.element[data-id="${overlap.elements[1]}"] .body.sel`);
pass('Anna chooses one of the two walls and it is selected in the plan');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Ben deletes the second wall: the warning goes from both; undo and redo bring it back and away.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const overBox = await box(ben, warnSecond);
await ben.mouse.click(overBox.x + overBox.width - 6, overBox.y + overBox.height / 2);
await ben.waitForSelector('#ribbon >> text=Delete');
await ben.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await ben.keyboard.press('Delete');
for (const page of [anna, ben]) {
  await warnCount(page, 0);
  await warnEmptyWords(page);
}
check((await serverWarnings()).length === 0, 'Ben deletes one of the two: the warning is gone from both browsers');
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await warnRowsAre(page, 'wall.overlap', 1);
pass("Ben's undo puts the wall back, and the overlap is listed again in both browsers");
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await warnCount(page, 0);
pass('his redo takes it away again, in both');

// A fresh load agrees with the server.
const warnFresh = await signIn('anna');
await warnFresh.waitForFunction(() => document.querySelector('#st-warnings')?.dataset.count === '0');
await warnFresh.context().close();
pass('a fresh load reads the same list, none');

console.log('\n   Schedules, in the project browser');
// Covers: app/tools/project/schedules.js crates/construct-schedules/
//   crates/construct-api/src/cloud/schedules.rs app/tools/architecture/room.js crates/construct-rooms/
//   crates/construct-spatial/ crates/construct-api/src/cloud/rooms.rs
//   crates/construct-api/src/cloud/spaces.rs crates/construct-regen/src/rooms.rs
//   crates/construct-regen/src/room_plan.rs crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Ben makes a schedule of rooms from the browser's Schedules group and Anna's list shows it. Its
// table is the server's: a heading for each field, a row for each room, each value as the server
// shows it, and it is asked for again after every entry of the log, so a room Anna places, renames
// or deletes changes the rows in both browsers. Ben sorts it, refuses himself a sort key twice,
// filters it, undoes and redoes the filter; choosing a row selects that room in Anna's plan. A
// fresh load agrees. Ben touches only the schedule and Anna only the rooms, so neither takes
// what the other touched within 30 s.
const scheduleLeaf = (name) => `#browser [data-act="stackschedule"]:has(span:text-is("${name}"))`;
const table = '#stack-sched table[data-schedule-table]';
const roomIdsOf = (page) =>
  page.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'room').map((p) => p.el.id).sort());
const rowIdsOf = (page) => page.locator(`${table} tr[data-row]`).evaluateAll((rows) => rows.map((r) => r.dataset.row));
const closeScheduleOf = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
// The rows of the open table, in the order shown, as [element, ...cells], once they are `want`.
const schedRows = async (page, want, label) => {
  const same = (found) => JSON.stringify(found) === JSON.stringify(want);
  const read = () =>
    page
      .locator(`${table} tbody tr`)
      .evaluateAll((rows) => rows.map((r) => [r.dataset.row, ...[...r.querySelectorAll('td')].map((td) => td.textContent)]))
      .catch(() => null);
  for (let tries = 0; tries < 100; tries += 1) {
    const found = await read();
    if (found && same(found)) return found;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}: the rows were ${JSON.stringify(await read())}, wanted ${JSON.stringify(want)}`);
};
const schedIds = async (page, ids, label) => {
  for (let tries = 0; tries < 100; tries += 1) {
    const found = [...(await rowIdsOf(page).catch(() => []))].sort();
    if (JSON.stringify(found) === JSON.stringify([...ids].sort())) return;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}: the rows were ${JSON.stringify(await rowIdsOf(page).catch(() => null))}, wanted ${JSON.stringify(ids)}`);
};
const areaOf = async (id) =>
  (await asAnna(`parameters/${id}`)).parameters?.find((p) => p.id === 'room.area')?.shown ?? '';
const stateOf = async (id) =>
  (await asAnna(`parameters/${id}`)).parameters?.find((p) => p.id === 'room.state')?.shown ?? '';

await toArchitecture(anna);
await toArchitecture(ben);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
check((await asAnna('schedules')).length === 0, 'the model has no schedules yet');

// Ben makes a schedule of rooms: a name and a category.
await ben.locator('#browser [data-key="new-schedule-name"]').fill('Room list');
await ben.locator('#browser [data-key="new-schedule-category"]').selectOption({ label: 'Rooms' });
await ben.locator('#browser [data-act="stacknewschedule"]').click();
await anna.waitForSelector(scheduleLeaf('Room list'));
await ben.waitForSelector(table);
const made = (await asAnna('schedules'))[0];
check(
  made.name === 'Room list' && made.category === 3300 && made.fields.join() === 'name',
  "Ben makes a schedule of rooms from the browser and the server holds it as a schedule record, listing the rooms' names",
);
pass("Anna's list shows the schedule Ben made, and Ben's browser opens its table");
const scheduleId = made.id;

// Its rows are the model's rooms: one row for each, the same IDs, the same names.
const firstRooms = await roomIdsOf(ben);
check(firstRooms.length === 1 && firstRooms[0] === roomId, "the model has the room Anna placed earlier, and only it");
await schedRows(ben, [[roomId, 'Studio A']], "Ben's table has a row for the room, with its name");
check(
  (await ben.locator(`${table} thead th`).allTextContents()).join('|') === 'Name',
  'a heading for the one field, from the server',
);

// Ben adds the room's area and state from the fields the server offers for rooms.
const offeredByServer = (await asAnna(`schedules/${scheduleId}`)).offered.map((f) => f.name);
check(
  ['Name', 'Type', 'State', 'Area', 'Perimeter', 'Volume'].every((name) => offeredByServer.includes(name)),
  `the fields the server offers for rooms include its name, type, state, area, perimeter and volume`,
);
const addField = async (name) => {
  await ben.locator('#stack-sched [data-key="sched-add-field"]').selectOption({ label: name });
  await ben.locator('#stack-sched [data-act="stackschedfieldadd"]').click();
};
// Each add sends the whole list of fields the table showed, so the next waits for the new heading.
const headings = (page, want) =>
  page.waitForFunction(
    (list) => [...document.querySelectorAll('#stack-sched table thead th')].map((th) => th.textContent).join('|') === list,
    want,
  );
await addField('Area');
await headings(ben, 'Name|Area');
await addField('State');
await headings(ben, 'Name|Area|State');
const studioArea = await areaOf(roomId);
check(/^[0-9.]+ m²$/.test(studioArea), `the server gives the room's area in the document's units, ${studioArea}`);
await schedRows(ben, [[roomId, 'Studio A', studioArea, await stateOf(roomId)]], "the row's values are the server's, with their units");
check((await stateOf(roomId)) === 'enclosed', 'the room is enclosed');

// Anna opens it from her list and sees the same table.
await anna.click(scheduleLeaf('Room list'));
await anna.waitForSelector(table);
await schedRows(anna, [[roomId, 'Studio A', studioArea, 'enclosed']], "Anna's table is the same");
await shot(anna, 'anna-schedule');
await closeScheduleOf(anna);
await closeScheduleOf(ben);

// Ben renames it in the browser: type the new name and press Enter.
await ben.click(scheduleLeaf('Room list'));
await ben.waitForSelector(table);
await closeScheduleOf(ben);
const scheduleName = `#browser input[data-key="schedule-name:${scheduleId}"]`;
await ben.waitForSelector(scheduleName);
await ben.locator(scheduleName).fill('Rooms by name');
await ben.locator(scheduleName).press('Enter');
await anna.waitForSelector(scheduleLeaf('Rooms by name'));
await ben.waitForSelector(scheduleLeaf('Rooms by name'));
check((await anna.locator(scheduleLeaf('Room list')).count()) === 0, "Ben renames the schedule and Anna's list shows the new name, not the old");
await ben.click(scheduleLeaf('Rooms by name'));
await ben.waitForSelector(table);

// Anna places a room in the other half of the building with the Room tool; Ben's table gains a row.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:room"]');
await anna.locator('#pv-side input[data-key="room-tool-name"]').fill('Store');
await anna.locator('#pv-side input[data-key="room-tool-name"]').press('Enter');
const storeClick = await onPlan(anna, 7000, 4000);
await anna.mouse.click(storeClick.x, storeClick.y);
await anna.keyboard.press('Escape');
await ben.waitForFunction((before) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'room').length === before + 1, firstRooms.length);
const storeId = (await roomIdsOf(ben)).find((id) => id !== roomId);
await schedIds(ben, [roomId, storeId], "Anna places a room: Ben's table has a row for it");
check(
  (await ben.locator(`${table} tr[data-row="${storeId}"] td`).first().textContent()) === 'Store',
  "the new row is the room's name, as the server gives it",
);
const storeState = await stateOf(storeId);
const storeArea = await areaOf(storeId);
await schedRows(
  ben,
  [[roomId, 'Studio A', studioArea, 'enclosed'], [storeId, 'Store', storeArea, storeState]].sort((a, b) => (a[0] < b[0] ? -1 : 1)),
  'the rows are in the order of the elements when nothing is sorted, with the server\'s values',
);
check(JSON.stringify(await roomIdsOf(ben)) === JSON.stringify([roomId, storeId].sort()), 'the rows are the rooms of the model, none more');
await anna.click(scheduleLeaf('Rooms by name'));
await anna.waitForSelector(table);
await schedIds(anna, [roomId, storeId], "Anna's own table has both rooms");
await shot(ben, 'ben-schedule-two-rooms');

// Ben sorts by name, up: Store comes before Studio A; then down: the other way round.
const sortBy = async (name, order) => {
  await ben.locator('#stack-sched [data-key="sched-sort-field"]').selectOption({ label: name });
  await ben.locator('#stack-sched [data-key="sched-sort-order"]').selectOption({ value: order });
  await ben.locator('#stack-sched [data-act="stackschedsortadd"]').click();
};
const namesInOrder = (page, want, label) =>
  page.waitForFunction(
    (list) => [...document.querySelectorAll('#stack-sched table tbody tr')].map((r) => r.querySelector('td').textContent).join('|') === list,
    want.join('|'),
    { timeout: 15000 },
  ).then(() => pass(label));
await sortBy('Name', 'ascending');
await namesInOrder(ben, ['Store', 'Studio A'], "Ben sorts by name, up: Store, then Studio A");
await namesInOrder(anna, ['Store', 'Studio A'], "Anna's table follows the sorting");
await ben.locator('#stack-sched [data-act="stackschedsortflip"]').click();
await namesInOrder(ben, ['Studio A', 'Store'], 'Ben turns the sorting down: Studio A, then Store');
await namesInOrder(anna, ['Studio A', 'Store'], "Anna's table follows");

// A sort key given twice is refused, in the server's words, in the Sorting part.
await sortBy('Name', 'ascending');
const sortWhere = `#stack-sched [data-problem="sched-sorting:${scheduleId}"]`;
await ben.waitForSelector(sortWhere);
const sortWords = await ben.locator(sortWhere).textContent();
check(/twice/.test(sortWords), `a sort key given twice is refused where it was made: "${sortWords}"`);
check((await ben.locator('#toast-m').textContent()) === sortWords, 'and the toast says the same');
check((await asAnna(`schedules/${scheduleId}`)).schedule.sorting.length === 1, 'the refused sorting changed nothing');
await namesInOrder(ben, ['Studio A', 'Store'], 'the rows stay as they were');

// Ben filters by name: only Studio A passes. The filter is the server's, so Anna's table follows.
await ben.locator('#stack-sched [data-key="sched-filter-field"]').selectOption({ label: 'Name' });
await ben.locator('#stack-sched [data-key="sched-filter-is"]').selectOption({ value: 'contains' });
await ben.locator('#stack-sched [data-key="sched-filter-value"]').fill('stud');
await ben.locator('#stack-sched [data-key="sched-filter-value"]').press('Enter');
await namesInOrder(ben, ['Studio A'], 'Ben filters the names to those containing "stud": one row');
await namesInOrder(anna, ['Studio A'], "Anna's table has the one row");
const heldFilters = (await asAnna(`schedules/${scheduleId}`)).schedule.filters;
check(
  heldFilters.length === 1 && heldFilters[0].field === 'name' && heldFilters[0].is === 'contains' && heldFilters[0].to.includes('stud'),
  `the server holds the filter as a field, a comparison and a value: ${JSON.stringify(heldFilters)}`,
);

// His undo takes the filter back and his redo puts it back; both browsers follow. The undo and redo
// buttons are behind the dialog's scrim, so he closes the table, presses one and opens it again.
const stepAs = async (page, act) => {
  await closeScheduleOf(page);
  await page.locator(`#qat [data-act="${act}"]:not([aria-disabled="true"])`).click();
  await page.click(scheduleLeaf('Rooms by name'));
  await page.waitForSelector(table);
};
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'schedule.filters');
await stepAs(ben, 'stackundo');
await namesInOrder(ben, ['Studio A', 'Store'], "Ben's undo takes the filter back: both rooms");
await namesInOrder(anna, ['Studio A', 'Store'], "Anna's table follows the undo");
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.redo);
await stepAs(ben, 'stackredo');
await namesInOrder(ben, ['Studio A'], "Ben's redo puts the filter back: one row");
await namesInOrder(anna, ['Studio A'], "Anna's table follows the redo");

// Ben takes the filter off with its Remove button.
await ben.locator('#stack-sched [data-filter-row] [data-act="stackschedfilteroff"]').click();
await namesInOrder(ben, ['Studio A', 'Store'], 'Ben removes the filter: both rooms again');
await namesInOrder(anna, ['Studio A', 'Store'], "Anna's table follows");

// Anna chooses the Store row: the room is selected in her plan, and the palette shows it.
await anna.locator(`${table} tr[data-row="${storeId}"]`).click();
await anna.waitForSelector('#pv-side input[data-key="room-name"][value="Store"]', { state: 'attached' });
await anna.waitForSelector(`${table} tr[data-row="${storeId}"][aria-selected="true"]`);
pass('Anna chooses the Store row and the room is selected: her properties palette shows it');
await closeScheduleOf(anna);

// Anna renames the selected room in the palette; the name changes in Ben's table, and the
// order with it (Ben's sorting is down).
await anna.locator('#pv-side input[data-key="room-name"]').fill('Pantry');
await anna.locator('#pv-side input[data-key="room-name"]').press('Enter');
await namesInOrder(ben, ['Studio A', 'Pantry'], "Anna renames the room: Ben's table has the new name");

// Anna deletes the room; the row goes from Ben's table.
await anna.locator('#pv-side [data-key="room-delete"]').click();
await schedIds(ben, [roomId], "Anna deletes the room: Ben's table has one row again");
await schedRows(ben, [[roomId, 'Studio A', studioArea, 'enclosed']], 'and it is the first room, unchanged');
check((await roomIdsOf(ben)).join() === roomId, "the rows are the model's rooms");

// A fresh load agrees: the same schedule in the list, the same rows.
const scheduleFresh = await signIn('anna');
await scheduleFresh.waitForSelector(scheduleLeaf('Rooms by name'));
await scheduleFresh.click(scheduleLeaf('Rooms by name'));
await scheduleFresh.waitForSelector(table);
await schedRows(scheduleFresh, [[roomId, 'Studio A', studioArea, 'enclosed']], 'a fresh load lists the schedule and gives the same row');
await scheduleFresh.context().close();

// Anna has the table open; Ben deletes the schedule from the browser, and Anna's list and her open
// table follow.
await anna.click(scheduleLeaf('Rooms by name'));
await anna.waitForSelector(table);
await closeScheduleOf(ben);
await ben.locator(`#browser [data-act="stackscheddelete"][data-a="${scheduleId}"]`).click();
await anna.waitForFunction(() => /deleted/.test(document.querySelector('#stack-sched')?.textContent ?? ''));
await closeScheduleOf(anna);
await anna.waitForFunction((name) => ![...document.querySelectorAll('#browser [data-act="stackschedule"] span')].some((s) => s.textContent === name), 'Rooms by name');
check((await asAnna('schedules')).length === 0, 'Ben deletes the schedule: Anna\'s list is empty again and the server holds none');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the schedules, matches the server's`);
}

console.log('\n   Crop region and view range, in a view');
// Covers: app/tools/project/crop.js app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/ app/core/undo.js crates/construct-api/src/cloud/undo.rs
// Anna opens Level 1's plan, then its Crop and range from the view's line in the browser, and Ben
// opens his own, which stays open and follows. She makes a crop (typing its corners and pressing
// Enter), and on a server with the geometry kernel both pages draw the plan cut at its edge with its
// outline; she hides the outline, turns the crop off and on, edits a corner, is turned back in the
// server's words for a corner that would turn it inside out, raises the plan's cut plane so the
// door goes, and removes the crop. Her undos and redos take each step back and forward, and Ben
// follows every one.
const cropView = 'VP-1';
const cropDialog = '#stack-manage';
const cropControl = (key) => `${cropDialog} [data-key="${key}"]`;
const cropDrawn = '#pv-canvas g.drawn';
const cropDoor = `${cropDrawn} line[data-element="D-101"]`;
// The view as the server lists it, read from the page.
const cropRead = (page) =>
  page.evaluate(
    (url) => fetch(url).then((r) => r.json()).then((list) => list.find((v) => v.id === 'VP-1')),
    `${model}/views`,
  );
// Waits until the server's view holds `want` at `path` (null for no value at all).
const cropWait = (page, path, want) =>
  page.waitForFunction(
    async ([url, steps, value]) => {
      const list = await fetch(url).then((r) => r.json());
      let at = list.find((v) => v.id === 'VP-1');
      for (const step of steps) at = at === null || at === undefined ? at : at[step];
      return (at ?? null) === value;
    },
    [`${model}/views`, path, want],
    { polling: 250 },
  );
// The far right of what the page draws of the server's plan, in millimetres: every line's ends and
// every hatch line's points, as the server wrote them.
const cropReach = (page) =>
  page.evaluate((sel) => {
    let far = Number.NEGATIVE_INFINITY;
    for (const line of document.querySelectorAll(`${sel} line`)) {
      far = Math.max(far, Number(line.getAttribute('x1')), Number(line.getAttribute('x2')));
    }
    for (const path of document.querySelectorAll(`${sel} path[data-material]`)) {
      const words = path.getAttribute('d').split(/\s+/);
      words.forEach((word, at) => {
        if (word === 'M' || word === 'L') far = Math.max(far, Number(words[at + 1]));
      });
    }
    return far;
  }, cropDrawn);
// The door in the drawing, waited for; a miss says what was drawn instead.
const cropDoorIs = async (page, state) => {
  try {
    await page.waitForSelector(cropDoor, { state, timeout: 20000 });
  } catch (error) {
    const seen = await page.evaluate(
      (sel) => ({
        elements: [...new Set([...document.querySelectorAll(`${sel} [data-element]`)].map((e) => e.dataset.element))],
        note: document.querySelector('.stack-plan-note')?.textContent ?? null,
      }),
      cropDrawn,
    );
    throw new Error(`the door was not ${state}: ${JSON.stringify(seen)}; ${error.message}`);
  }
};
const cropFrame = (page) => page.locator(`${cropDrawn} line[data-role="crop"]`);
// Waits until the page's drawing reaches no further right than `limit` (and has something drawn).
const cropWithin = (page, limit) =>
  page.waitForFunction(
    ([sel, most]) => {
      const lines = [...document.querySelectorAll(`${sel} line`)];
      if (!lines.length) return false;
      let far = Number.NEGATIVE_INFINITY;
      for (const line of lines) far = Math.max(far, Number(line.getAttribute('x1')), Number(line.getAttribute('x2')));
      for (const path of document.querySelectorAll(`${sel} path[data-material]`)) {
        const words = path.getAttribute('d').split(/\s+/);
        words.forEach((word, at) => {
          if (word === 'M' || word === 'L') far = Math.max(far, Number(words[at + 1]));
        });
      }
      return far <= most;
    },
    [cropDrawn, limit],
  );
const cropBeyond = (page, limit) =>
  page.waitForFunction(
    ([sel, most]) =>
      [...document.querySelectorAll(`${sel} line`)].some(
        (line) => Number(line.getAttribute('x1')) > most || Number(line.getAttribute('x2')) > most,
      ),
    [cropDrawn, limit],
  );

await anna.click(viewLeaf('Level 1 plan'));
await ben.click(viewLeaf('Level 1 plan'));
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropDoorIs(page, 'attached');
    await cropBeyond(page, 6000);
    check((await cropFrame(page).count()) === 0, 'a view with no crop draws no outline');
  }
}
// The crop is sized round the door as it is drawn now (earlier sections moved things): whole metres
// past its right end for the wide crop, to its right end for the narrow one, and wide enough up and
// down to hold it.
let cropWide = 6000;
let cropNarrow = 4000;
let cropBottom = -500;
let cropTop = 8500;
if (withKernel) {
  // A redraw takes the lines away for a moment: wait until they are there to be read.
  const found = await anna.waitForFunction((sel) => {
    const ends = [...document.querySelectorAll(sel)].flatMap((l) => [
      [Number(l.getAttribute('x1')), -Number(l.getAttribute('y1'))],
      [Number(l.getAttribute('x2')), -Number(l.getAttribute('y2'))],
    ]);
    if (!ends.length) return false;
    return { right: Math.max(...ends.map((e) => e[0])), low: Math.min(...ends.map((e) => e[1])), high: Math.max(...ends.map((e) => e[1])) };
  }, cropDoor);
  const door = await found.jsonValue();
  cropNarrow = Math.ceil(door.right / 1000) * 1000;
  cropWide = cropNarrow + 1000;
  cropBottom = Math.min(cropBottom, Math.floor(door.low) - 500);
  cropTop = Math.max(cropTop, Math.ceil(door.high) + 500);
  pass(`the door is drawn up to ${door.right} mm: the crops are sized to hold it`);
}
await anna.click('#browser [data-act="stackviewcrop"]');
await anna.waitForSelector(`${cropDialog} [data-crop-none]`);
await ben.click('#browser [data-act="stackviewcrop"]');
await ben.waitForSelector(`${cropDialog} [data-crop-none]`);
check(
  (await anna.locator(cropControl('range-offset:cut')).inputValue()) === '1200 mm' &&
    (await anna.locator(cropControl('range-level:cut')).inputValue()) === '1',
  "the dialog shows the plan's cut plane: 1200 mm above Level 1",
);

// A crop made by typing its corners: its outline and what it holds come to both pages.
await anna.locator(cropControl('crop-new-minx')).fill('0');
await anna.locator(cropControl('crop-new-miny')).fill(`${cropBottom}`);
await anna.locator(cropControl('crop-new-maxx')).fill(`${cropWide} mm`);
await anna.locator(cropControl('crop-new-maxy')).fill(`${cropTop} mm`);
await anna.locator(cropControl('crop-new-maxy')).press('Enter');
await anna.waitForSelector(`${cropDialog} [data-crop-state="on-shown"]`);
await ben.waitForSelector(`${cropDialog} [data-crop-state="on-shown"]`);
await ben.waitForFunction(
  ([right, bottom]) =>
    document.querySelector('#stack-manage [data-key="crop-maxx"]')?.value === right &&
    document.querySelector('#stack-manage [data-key="crop-miny"]')?.value === bottom,
  [`${cropWide} mm`, `${cropBottom} mm`],
);
pass("Ben's dialog shows the corners Anna typed, as the server reads them");
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropWithin(page, cropWide);
    await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 4, `${cropDrawn} line[data-role="crop"]`);
    // A line has no area, so the drawn plan as a whole is what is looked at.
    const plan = await boxOf(page.locator(cropDrawn), 'the drawn plan');
    check(plan.width > 0 && plan.height > 0, 'the cut plan and its four-line outline are drawn on the page');
  }
  pass("the plan is cut at the crop's edge in both browsers: no line or hatch runs past its right edge");
}
await shot(anna, 'anna-crop');

// Hiding the outline takes it away and keeps the cut; turning the crop off gives the whole plan.
await anna.locator(cropControl('crop-shown')).uncheck();
await anna.waitForSelector(`${cropDialog} [data-crop-state="on-hidden"]`);
await ben.waitForSelector(`${cropDialog} [data-crop-state="on-hidden"]`);
if (withKernel) {
  for (const page of [anna, ben]) {
    await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 0, `${cropDrawn} line[data-role="crop"]`);
    await cropWithin(page, cropWide);
  }
  pass('a hidden outline is gone from both pages while the plan stays cut');
}
await anna.locator(cropControl('crop-shown')).check();
await anna.locator(cropControl('crop-on')).uncheck();
await anna.waitForSelector(`${cropDialog} [data-crop-state="off-shown"]`);
await ben.waitForSelector(`${cropDialog} [data-crop-state="off-shown"]`);
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropBeyond(page, cropWide);
    await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 4, `${cropDrawn} line[data-role="crop"]`);
  }
  pass('a crop that is off draws the whole plan with its outline, in both browsers');
}
await anna.locator(cropControl('crop-on')).check();
await anna.waitForSelector(`${cropDialog} [data-crop-state="on-shown"]`);

// Editing a corner moves the cut.
await anna.locator(cropControl('crop-maxx')).fill(`${cropNarrow} mm`);
await anna.locator(cropControl('crop-maxx')).press('Enter');
await cropWait(ben, ['crop', 'region', 'corners', 2, 'x'], `${cropNarrow} mm`);
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropWithin(page, cropNarrow);
    await cropDoorIs(page, 'attached');
  }
  pass('a corner moved in: both plans are cut there, and the door inside it is still drawn');
}
await ben.waitForFunction(
  (want) => document.querySelector('#stack-manage [data-key="crop-maxx"]')?.value === want,
  `${cropNarrow} mm`,
);
pass("Ben's dialog follows the corner");

// A corner that would turn the rectangle inside out is turned back in the server's words.
await anna.locator(cropControl('crop-maxx')).fill('-1 m');
await anna.locator(cropControl('crop-maxx')).press('Enter');
await anna.waitForSelector(`${cropDialog} [data-problem="crop"]`);
const cropWords = await anna.locator(`${cropDialog} [data-problem="crop"]`).textContent();
check(
  /lower left corner below and left of its upper right/.test(cropWords),
  `the refusal reads: ${cropWords}`,
);
check((await cropRead(ben)).crop.region.corners[2].x === `${cropNarrow} mm`, 'and the crop is as it was');

// Raising the cut plane takes the door away in both browsers; the top goes up first so the range
// stays in order, and a cut above the top is turned back in words.
await anna.locator(cropControl('range-offset:cut')).fill('2.5 m');
await anna.locator(cropControl('range-offset:cut')).press('Enter');
await anna.waitForSelector(`${cropDialog} [data-problem="range"]`);
check(
  (await cropRead(ben)).range.cut.offset === '1200 mm',
  'a cut plane above the top is turned back, and the range is as it was',
);
await anna.locator(cropControl('range-offset:top')).fill('3.5 m');
await anna.locator(cropControl('range-offset:top')).press('Enter');
await cropWait(ben, ['range', 'top', 'offset'], '3500 mm');
await anna.locator(cropControl('range-offset:cut')).fill('2.5 m');
await anna.locator(cropControl('range-offset:cut')).press('Enter');
await cropWait(ben, ['range', 'heights', 'cut'], '2500 mm');
await ben.waitForFunction(
  () => document.querySelector('#stack-manage [data-key="range-offset:cut"]')?.value === '2500 mm',
);
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropDoorIs(page, 'detached');
    await page.waitForSelector(`${cropDrawn} line[data-element="W-101"]`, { state: 'attached' });
  }
  pass('the cut plane at 2500 mm: the door (2100 mm high) is not cut and the wall is, in both browsers');
}

// Her undos take the heights back, then the corner; Ben follows each.
await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await anna.waitForSelector('#dlg', { state: 'hidden' });
await anna.click('#qat [data-act="stackundo"]');
await cropWait(ben, ['range', 'cut', 'offset'], '1200 mm');
await anna.click('#qat [data-act="stackundo"]');
await cropWait(ben, ['range', 'top', 'offset'], '2300 mm');
if (withKernel) {
  for (const page of [anna, ben]) await cropDoorIs(page, 'attached');
}
pass('her two undos put the heights back, the door is drawn again, and Ben follows');
await anna.click('#qat [data-act="stackundo"]');
await cropWait(ben, ['crop', 'region', 'corners', 2, 'x'], `${cropWide} mm`);
if (withKernel) {
  for (const page of [anna, ben]) await cropWithin(page, cropWide);
}
pass('her next undo puts the corner back, and Ben follows');

// Removing the crop gives the whole plan back; undo and redo go there and back.
await anna.click('#browser [data-act="stackviewcrop"]');
await anna.waitForSelector(`${cropDialog} [data-crop-state="on-shown"]`);
await anna.click(cropControl('crop-clear'));
await anna.waitForSelector(`${cropDialog} [data-crop-none]`);
await ben.waitForSelector(`${cropDialog} [data-crop-none]`);
if (withKernel) {
  for (const page of [anna, ben]) {
    await cropBeyond(page, cropWide);
    await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 0, `${cropDrawn} line[data-role="crop"]`);
  }
}
check((await cropRead(ben)).crop === null, 'the crop removed, the view has none in either browser');
await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await anna.waitForSelector('#dlg', { state: 'hidden' });
await anna.click('#qat [data-act="stackundo"]');
await ben.waitForSelector(`${cropDialog} [data-crop-state="on-shown"]`);
if (withKernel) {
  for (const page of [anna, ben]) await cropWithin(page, cropWide);
}
pass('her undo brings the crop back and the plan is cut again, in both browsers');
await anna.click('#qat [data-act="stackredo"]');
await ben.waitForSelector(`${cropDialog} [data-crop-none]`);
if (withKernel) {
  for (const page of [anna, ben]) await cropBeyond(page, cropWide);
}
pass('her redo removes it again');
await ben.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await ben.waitForSelector('#dlg', { state: 'hidden' });


console.log('\n   Curtain walls');
// Covers: app/tools/architecture/curtain.js crates/construct-curtain/
//   crates/construct-api/src/cloud/curtains.rs crates/construct-regen/src/curtains.rs
//   crates/construct-regen/src/curtain_plan.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs crates/construct-types/
//   crates/construct-materials/ crates/construct-regen/src/catalog.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a curtain wall of the Storefront type with the curtain wall tool, six metres along and
// 2.2 m high; Ben sees its panels and mullions drawn from the display the server's shapes agree with.
// She picks it, reads what the server works out of it and lets go. Ben picks it and adds a vertical
// grid line from the palette: both browsers draw the new panel and read the new count. Ben lets go;
// Anna swaps one panel for a door of the library and both draw the door; Ben's undo is turned back
// because the wall has been changed since. Anna's own undo takes the door back, and then Ben's undo
// takes the grid line away and his redo puts it back. Anna deletes the wall and undoes the delete.
// Last she draws a wall and embeds a curtain wall in it by picking it, and both browsers draw it
// inside that wall, where the server seats it. Nobody changes what the other touched in the last 30 s
// without the other letting go first, and an undo or a redo claims the element it writes too.
const cwHome = async (page) => {
  await toArchitecture(page);
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await cwHome(anna);
await cwHome(ben);
const cwKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:curtain"]');
const cwTypeField = '#pv-side select[data-key="curtain-type"]';
await anna.waitForSelector(`${cwTypeField} option[value="curtain-storefront"]`, { state: 'attached' });
check(
  (await asAnna('curtain-types')).types.length === 3 && (await anna.locator(`${cwTypeField} option`).count()) === 3,
  'the curtain wall tool has the server make its default curtain wall types through the log, and offers them',
);
await anna.locator(cwTypeField).selectOption({ label: 'Storefront' });
await anna.locator('#pv-side select[data-key="curtain-top"]').selectOption({ label: 'A height' });
await anna.locator('#pv-side input[data-key="curtain-height"]').fill('2200 mm');
await anna.locator('#pv-side input[data-key="curtain-height"]').press('Enter');
const cwFrom = await onPlan(anna, 0, 10000);
const cwTo = await onPlan(anna, 6000, 10000);
await anna.mouse.click(cwFrom.x, cwFrom.y);
await anna.mouse.click(cwTo.x, cwTo.y);
const cwOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'curtain' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cwOf, cwKnown);
const cwId = await ben.evaluate(cwOf, cwKnown);
await anna.keyboard.press('Escape');
const cwParts = ([id, what, count]) =>
  document.querySelectorAll(`g.element[data-id="${id}"] polygon.part[data-function${what}]`).length === count;
const cwGlazed = (id, count) => [id, '="panel.glazed"', count];
const cwPanels = async () => Number.parseInt((await asAnna(`parameters/${cwId}`)).parameters.find((p) => p.id === 'curtain.panels')?.shown, 10);
await until(cwPanels, (count) => count === 5, 'the server counts five panels in the curtain wall');
for (const page of [anna, ben]) await page.waitForFunction(cwParts, cwGlazed(cwId, 5));
const cwRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, cwId);
check(
  cwRecord.kind === 'curtain' &&
    cwRecord.recipe.op === 'wall.curtain' &&
    cwRecord.props['@type'] === 'curtain-storefront' &&
    cwRecord.recipe.args.curtain.type === 'curtain',
  "Anna's curtain wall is in Ben's browser: its own kind, of the Storefront type, reading its grid from its type",
);
pass('both browsers draw its five glazed panels, each the server\'s own, and the mullions between them');
await shot(anna, 'anna-curtain-wall');

// She picks it: the palette lists what the server works out of it, its grid lines and its panels.
const cwPick = async (page, id) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  // Diagnostics only: the drawing's changes are counted from here, so that a pick that finds
  // nothing can say how often the plan was drawn again between reading the box and the click.
  await page.evaluate(() => {
    window.__cwRedraws = 0;
    window.__cwWatch?.disconnect();
    window.__cwWatch = new MutationObserver((list) => {
      window.__cwRedraws += list.length;
    });
    window.__cwWatch.observe(document.querySelector('#pv-canvas'), { childList: true, subtree: true });
  });
  const at = await box(page, id);
  const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
  const untilClick = await page.evaluate(() => window.__cwRedraws);
  await page.mouse.click(x, y);
  try {
    await page.waitForSelector('#pv-side [data-curtain-element]');
  } catch (error) {
    const seen = await page.evaluate(
      ([who, px, py, before]) => {
        const hit = document.elementFromPoint(px, py);
        return {
          under: hit
            ? {
                tag: hit.tagName,
                classes: hit.getAttribute('class') ?? '',
                id: hit.closest('[data-id]')?.dataset.id ?? null,
                text: (hit.textContent ?? '').slice(0, 60),
              }
            : null,
          selected: [...document.querySelectorAll('g.element')].filter((g) => g.querySelector('.sel')).map((g) => g.dataset.id),
          wantedDrawn: Boolean(document.querySelector(`g.element[data-id="${who}"]`)),
          wantedHeld: window.spare.claims.get(who)?.person ?? null,
          redrawsBeforeClick: before,
          redrawsAfterClick: window.__cwRedraws - before,
          side: document.querySelector('#pv-side')?.innerText.slice(0, 160),
        };
      },
      [id, x, y, untilClick],
    );
    console.log(`      pick of ${id} at ${Math.round(x)},${Math.round(y)} found no curtain wall palette: ${JSON.stringify(seen)}`);
    throw error;
  }
};
const cwLetGo = (page) => page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await cwPick(anna, cwId);
await anna.waitForSelector('#pv-side [data-read-only="curtain.panels"]');
check(
  (await anna.locator('#pv-side [data-read-only="curtain.panels"]').textContent()) === '5' &&
    (await anna.locator('#pv-side [data-curtain-lines] button').count()) === 4 &&
    (await anna.locator('#pv-side [data-curtain-panels] select').count()) === 5,
  'the palette reads five panels from the server, lists the four lines inside the wall to remove and a swap list for each panel',
);
await cwLetGo(anna);
await ben.waitForFunction((id) => !window.spare.claims.has(id), cwId);

// Ben adds a vertical line half way along the first column: one more panel, in both browsers.
await cwPick(ben, cwId);
await ben.locator('#pv-side select[data-key="curtain-line-direction"]').selectOption('vertical');
await ben.locator('#pv-side input[data-key="curtain-line-at"]').fill('600 mm');
await ben.locator('#pv-side input[data-key="curtain-line-at"]').press('Enter');
await until(cwPanels, (count) => count === 6, 'the server counts six panels once Ben has added a line');
for (const page of [anna, ben]) await page.waitForFunction(cwParts, cwGlazed(cwId, 6));
await ben.waitForFunction(() => document.querySelector('#pv-side [data-read-only="curtain.panels"]')?.textContent === '6');
check(
  (await ben.locator('#pv-side [data-curtain-lines] button').count()) === 5,
  "Ben adds a vertical line at 600 mm: both browsers draw the new panel, and Ben's palette reads six panels and lists the new line",
);
await shot(ben, 'ben-curtain-line');
await cwLetGo(ben);
await anna.waitForFunction((id) => !window.spare.claims.has(id), cwId);

// Anna swaps the panel that starts at 1200 mm for a door of the library; both browsers draw the door.
await cwPick(anna, cwId);
const cwSwap = '#pv-side select[data-key="curtain-panel:1200 mm:0 mm"]';
await anna.waitForSelector(cwSwap);
const cwDoor = await anna.locator(cwSwap).evaluate((select) => [...select.options].find((o) => o.value.startsWith('door:'))?.value);
check(Boolean(cwDoor), "the swap list offers the library's door types");
await anna.locator(cwSwap).selectOption({ value: cwDoor });
await until(
  async () => (await asAnna(`filled/${cwId}`)).curtain?.panels.find((p) => p.at[0] === '1200 mm' && p.at[1] === '0 mm')?.kind,
  (kind) => kind === 'door',
  'the server holds the swapped panel as a door',
);
const cwDoorParts = (id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part[data-function^="door."]`).length > 0;
for (const page of [anna, ben]) {
  await page.waitForFunction(cwParts, cwGlazed(cwId, 5));
  await page.waitForFunction(cwDoorParts, cwId);
}
pass("Anna swaps a panel for a door: both browsers draw the door's parts in its place, and one panel fewer of glass");
await shot(anna, 'anna-curtain-door');
await cwLetGo(anna);
await ben.waitForFunction((id) => !window.spare.claims.has(id), cwId);

// Ben's undo is his grid line, but Anna has changed the wall since: it is turned back in words.
await ben.click('#qat [data-act="stackundo"]');
await ben.waitForFunction(() => document.getElementById('toast-m').textContent.includes('Anna has changed'));
check(
  (await cwPanels()) === 6 && (await ben.evaluate(cwDoorParts, cwId)),
  "Ben's undo is turned back with the server's words, because Anna changed the wall since, and changes nothing",
);

// Her own undo takes the door out; then his takes the line away, and his redo puts it back.
await anna.click('#qat [data-act="stackundo"]');
for (const page of [anna, ben]) {
  await page.waitForFunction(cwParts, cwGlazed(cwId, 6));
  await page.waitForFunction((id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part[data-function^="door."]`).length === 0, cwId);
}
pass("Anna's undo takes the door out and the glass panel is back, in both browsers");
await cwPick(anna, cwId);
await cwLetGo(anna);
await ben.waitForFunction((id) => !window.spare.claims.has(id), cwId);
await ben.click('#qat [data-act="stackundo"]');
await until(cwPanels, (count) => count === 5, "the server counts five panels once Ben's undo has taken his line away");
for (const page of [anna, ben]) await page.waitForFunction(cwParts, cwGlazed(cwId, 5));
pass("Ben's undo takes his grid line away, and both browsers draw five panels");
await ben.click('#qat [data-act="stackredo"]');
await until(cwPanels, (count) => count === 6, "the server counts six panels once Ben's redo has put his line back");
for (const page of [anna, ben]) await page.waitForFunction(cwParts, cwGlazed(cwId, 6));
pass('his redo puts the line back, and both browsers draw six panels');
await cwPick(ben, cwId);
await cwLetGo(ben);
await anna.waitForFunction((id) => !window.spare.claims.has(id), cwId);

// Anna deletes the curtain wall and undoes the delete.
await cwPick(anna, cwId);
await anna.keyboard.press('Delete');
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${cwId}"]`, { state: 'detached' });
await anna.click('#qat [data-act="stackundo"]');
for (const page of [anna, ben]) await page.waitForFunction(cwParts, cwGlazed(cwId, 6));
pass('Anna deletes the curtain wall and it goes in both browsers; her undo brings it back with its six panels');
await cwPick(anna, cwId);
await cwLetGo(anna);
await ben.waitForFunction((id) => !window.spare.claims.has(id), cwId);

// A wall of Anna's, and a curtain wall embedded in it by picking it.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const cwWallKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const cwWallFrom = await onPlan(anna, 7000, 10300);
const cwWallTo = await onPlan(anna, 11000, 10300);
await anna.mouse.click(cwWallFrom.x, cwWallFrom.y);
await anna.mouse.click(cwWallTo.x, cwWallTo.y);
const cwWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cwWallOf, cwWallKnown);
const cwWall = await ben.evaluate(cwWallOf, cwWallKnown);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:curtain"]');
await anna.locator('#pv-side select[data-key="curtain-mode"]').selectOption('embed');
await anna.locator('#pv-side input[data-key="curtain-length"]').fill('1200');
await anna.locator('#pv-side input[data-key="curtain-length"]').press('Enter');
const cwWallBox = await box(anna, cwWall);
const cwKnownNow = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.mouse.click(cwWallBox.x + cwWallBox.width / 2, cwWallBox.y + cwWallBox.height / 2);
await ben.waitForFunction(cwOf, cwKnownNow);
const cwEmbedded = await ben.evaluate(cwOf, cwKnownNow);
await anna.keyboard.press('Escape');
const cwEmbeddedRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, cwEmbedded);
check(
  cwEmbeddedRecord.references[0]?.kind === 'face' &&
    cwEmbeddedRecord.references[0].element === cwWall &&
    /^length:q0:/.test(cwEmbeddedRecord.props['@host.along']) &&
    cwEmbeddedRecord.recipe.args.length === `length:q0:${1200 * 6400}`,
  "the curtain wall Anna embeds is in Ben's browser: hosted on a named face of her wall, 1200 mm long",
);
const cwEmbeddedDrawn = (id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
for (const page of [anna, ben]) await page.waitForFunction(cwEmbeddedDrawn, cwEmbedded);
for (const page of [anna, ben]) {
  const inside = await box(page, cwEmbedded);
  const host = await box(page, cwWall);
  check(
    inside.x >= host.x - 1 &&
      inside.x + inside.width <= host.x + host.width + 1 &&
      inside.y < host.y + host.height &&
      inside.y + inside.height > host.y,
    'it is drawn inside the wall it is embedded in, along its line, where the server seats it',
  );
}
await shot(ben, 'ben-curtain-embedded');
if (withKernel) {
  const cwCut = (names) => names.some((n) => n.role === `tool(${cwEmbedded}).head`);
  await until(async () => (await asAnna(`shape/${cwWall}`)).built.result.shape?.names ?? [], cwCut, 'the server cuts the wall for the curtain wall');
  await ben.waitForFunction(
    ([wall, id]) => window.spare.elements.get(wall)?.shape?.names?.some((n) => n.role === `tool(${id}).head`),
    [cwWall, cwEmbedded],
  );
  pass("the embedded curtain wall cuts its wall, on the server and as Ben's page builds it");
} else {
  pass("(the stand-in cuts no openings: the kernel's run checks the wall's cut)");
}
const cwFresh = await signIn('anna');
await cwFresh.waitForFunction(cwParts, cwGlazed(cwId, 6));
await cwFresh.waitForFunction(cwEmbeddedDrawn, cwEmbedded);
pass('a fresh load draws both curtain walls as the open pages do');
await cwFresh.context().close();
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the curtain walls' and the wall cut for one included, matches the server's`);
}

console.log('\n   View templates, element overrides and view filters');
// Covers: app/tools/project/templates.js crates/construct-api/src/cloud/view_templates.rs
//   app/tools/project/graphics.js app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/ crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Anna opens Level 1's plan and sets an override on one wall (a colour and halftone, then hiding it,
// then clearing it) from the Overrides dialog on the view's line, and Ben's page reads it and, on
// a server with the geometry kernel, both draw it. She gives walls a text parameter and a filter on
// it with a colour, and a second filter that matches too: the first in the list wins the colour, and
// moving it down gives the colour to the other. Then she makes a view template from the view, ties
// the view to it and changes the template (its scale, then what walls cut): Ben's page, which has the
// same view open, follows each change at once, and his try to give the tied view a graphics rule of
// its own is turned back in the server's words. She unties the view, which keeps what it showed,
// and deletes the template. Each step is read from the server's lists in both pages; the drawing
// is checked on the kernel's server only, which is the one that draws.
const vtKernel = process.env.STACK_GEOMETRY === 'kernel';
const vtView = 'VP-1';
const vtLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const vtDialog = '#stack-manage';
const vtField = (key) => `${vtDialog} [data-key="${key}"]`;
const vtWall = '#pv-canvas g.drawn line[data-element="W-101"]';
const vtClose = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
// Waits until a list the server reads satisfies a test, written as the source of a function of the
// list (it is read in the page, where the list is fetched).
const vtUntil = (page, path, source) =>
  page.waitForFunction(
    async ([url, test]) => {
      const data = await fetch(url).then((r) => r.json());
      // eslint-disable-next-line no-eval
      return eval(test)(data);
    },
    [`${model}/${path}`, source],
    { polling: 250 },
  );
const vtStrokes = (page, colour) => page.locator(`#pv-canvas g.drawn line[stroke="${colour}"]`);

await toArchitecture(anna);
await toArchitecture(ben);
await anna.click(vtLeaf('Level 1 plan'));
await ben.click(vtLeaf('Level 1 plan'));
let vtPlain = null;
if (vtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(vtWall, { state: 'attached' });
  vtPlain = await ben.locator(vtWall).first().getAttribute('stroke-width');
}

// --- An override on one wall.
await anna.keyboard.press('Escape');
let vtSelected = false;
for (const at of [0.1, 0.9, 0.5, 0.3, 0.7]) {
  const where = await box(anna, 'W-101');
  await anna.mouse.click(where.x + where.width * at, where.y + where.height / 2);
  vtSelected = (await anna.locator('g.element[data-id="W-101"] .body.sel').count()) === 1;
  if (vtSelected) break;
}
check(vtSelected, 'Anna selects the wall W-101 in the plan');
await anna.click('#browser [data-act="stackviewoverrides"]');
await anna.waitForSelector(`${vtDialog} [data-ov-element="W-101"]`);
await anna.locator(vtField('ov-use-colour')).check();
await anna.locator(vtField('ov-colour')).fill('#1040c0');
await anna.locator(vtField('ov-halftone')).check();
await anna.click(vtField('ov-make'));
await anna.waitForSelector(`${vtDialog} [data-override="W-101"]:has-text("#1040c0")`);
await vtUntil(
  ben,
  `views/${vtView}/overrides`,
  '(l) => l.overrides.length === 1 && l.overrides[0].element === "W-101" && l.overrides[0].look.halftone === true && l.overrides[0].look.colour.join() === "16,64,192"',
);
pass("Anna gives the wall a colour and halftone in this view: Ben's page reads the override");
if (vtKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${vtWall}[stroke="#1040c0"][opacity="0.5"]`, { state: 'attached' });
    check(
      (await vtStrokes(page, '#1040c0').evaluateAll((lines) => lines.every((l) => l.dataset.element === 'W-101'))) === true,
      "only that wall's lines are drawn in its colour, in both browsers",
    );
  }
}
await shot(anna, 'anna-element-override');
await anna.locator(vtField('ov-hide')).check();
await anna.click(vtField('ov-make'));
await vtUntil(ben, `views/${vtView}/overrides`, '(l) => l.overrides[0].look.shown === false && l.overrides[0].look.halftone === true');
if (vtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(vtWall, { state: 'detached' });
  pass('the wall hidden in this view leaves the drawing in both browsers, the other walls stay');
} else {
  pass("the wall hidden in this view: Ben's page reads it");
}
await anna.click(`${vtDialog} [data-act="stackoverrideclear"][data-a="W-101"]`);
await anna.waitForSelector(`${vtDialog} [data-ov-none]`);
await vtUntil(ben, `views/${vtView}/overrides`, '(l) => l.overrides.length === 0');
if (vtKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(vtWall, { state: 'attached' });
    await page.waitForFunction((sel) => !document.querySelector(sel), `${vtWall}[stroke="#1040c0"]`);
  }
}
pass('one clear takes the override away, and the wall is drawn as it was in both browsers');
await vtClose(anna);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// --- Two filters on a parameter of walls.
await anna.evaluate(() => {
  const definition = { id: 'P-vtfire', name: 'Fire rating', kind: 'text', holder: 'instance', choices: [] };
  window.spare.edit('parameter.define', { definition });
  window.spare.edit('parameter.bind', { parameter: 'P-vtfire', categories: [100] });
});
await anna.waitForFunction(() => window.spare.pending.length === 0);
const vtRate = async (value) => {
  await anna.evaluate((text) => window.spare.edit('element.param', { element: 'W-101', parameter: 'P-vtfire', value: text }), value);
  await anna.waitForFunction(() => window.spare.pending.length === 0);
};
await vtRate('1h');
await anna.click('#browser [data-act="stackviewfilters"]');
await anna.waitForSelector(vtField('filter-name'));
await anna.locator(vtField('filter-category')).selectOption('100');
await anna.waitForFunction((sel) => [...document.querySelectorAll(`${sel} option`)].some((o) => o.value === 'P-vtfire'), vtField('filter-parameter'));
await anna.locator(vtField('filter-parameter')).selectOption('P-vtfire');
await anna.locator(vtField('filter-name')).fill('One hour');
await anna.locator(vtField('filter-value')).fill('1h');
await anna.locator(vtField('filter-use-colour')).check();
await anna.locator(vtField('filter-colour')).fill('#10a040');
await anna.click(vtField('filter-make'));
await anna.waitForSelector(`${vtDialog} [data-filter]:has-text("One hour")`);
await anna.locator(vtField('filter-name')).fill('Rated');
await anna.locator(vtField('filter-value')).fill('h');
await anna.locator(vtField('filter-op')).selectOption('contains');
await anna.locator(vtField('filter-colour')).fill('#c01010');
await anna.locator(vtField('filter-halftone')).check();
await anna.click(vtField('filter-make'));
await anna.waitForSelector(`${vtDialog} [data-filter]:has-text("Rated")`);
await vtUntil(
  ben,
  `views/${vtView}/filters`,
  '(l) => l.filters.map((f) => f.name).join() === "One hour,Rated" && l.filters[0].parameter_name === "Fire rating" && l.filters[1].op === "contains"',
);
pass("Anna adds two filters on a wall parameter: Ben's page reads them in their order");
if (vtKernel) {
  for (const page of [anna, ben]) {
    // Both match the wall rated 1h: the first filter wins the colour, the second adds the halftone.
    await page.waitForSelector(`${vtWall}[stroke="#10a040"][opacity="0.5"]`, { state: 'attached' });
  }
  pass("the wall rated 1h is drawn in the first filter's colour and the second's halftone, in both browsers");
}
// Moving the first filter down gives the colour to the other: the order decides.
await anna.locator(`${vtDialog} [data-filter] [data-act="stackfilterdown"]`).first().click();
await vtUntil(ben, `views/${vtView}/filters`, '(l) => l.filters.map((f) => f.name).join() === "Rated,One hour"');
if (vtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${vtWall}[stroke="#c01010"]`, { state: 'attached' });
}
pass('moving a filter down gives its colour to the one that is now first, and Ben follows');
// A parameter that changes changes the drawing: a rating no filter matches draws the wall as it was.
await vtRate('none');
if (vtKernel) {
  for (const page of [anna, ben]) {
    await page.waitForFunction((sel) => !document.querySelector(sel), `${vtWall}[stroke="#c01010"]`);
    await page.waitForSelector(`${vtWall}:not([stroke="#c01010"]):not([stroke="#10a040"])`, { state: 'attached' });
  }
  await vtRate('1h');
  for (const page of [anna, ben]) await page.waitForSelector(`${vtWall}[stroke="#c01010"]`, { state: 'attached' });
  pass("the wall's rating changed and changed back: the filters are asked again and the drawing follows in both browsers");
}
for (const name of ['Rated', 'One hour']) {
  await anna.locator(`${vtDialog} [data-filter]:has-text("${name}") [data-act="stackfilteroff"]`).click();
  await anna.waitForFunction((n) => ![...document.querySelectorAll('#stack-manage [data-filter]')].some((row) => row.textContent.includes(n)), name);
}
await vtUntil(ben, `views/${vtView}/filters`, '(l) => l.filters.length === 0');
await vtClose(anna);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// --- A view template, tied to the view.
await anna.click('#browser [data-act="stackviewtemplates"]');
await anna.waitForSelector(vtField('new-template-name'));
await anna.locator(vtField('new-template-name')).fill('Working plan');
await anna.locator(vtField('new-template-name')).press('Enter');
await anna.waitForSelector(`${vtDialog} [data-template]:has(h3:text-is("Working plan"))`);
const vtTemplate = (await asAnna('view-templates'))[0].id;
check((await asAnna('view-templates')).length === 1, 'Anna makes a view template from the view');
await anna.click(`${vtDialog} [data-act="stacktpltie"][data-a="${vtTemplate}"]`);
await anna.waitForSelector(`${vtDialog} [data-tpl-tied="${vtTemplate}"]`);
await ben.waitForSelector(`#browser [data-view-follows="${vtTemplate}"]:has-text("Follows Working plan")`);
pass("Anna ties the view to the template and Ben's browser says the view follows it");

// She changes the template's scale: the view in Ben's page changes with it.
const vtOldScale = (await asAnna('views')).find((v) => v.id === vtView).scale;
await anna.locator(`${vtDialog} [data-key="tpl-scale:${vtTemplate}"]`).fill('20');
await anna.locator(`${vtDialog} [data-key="tpl-scale:${vtTemplate}"]`).press('Enter');
await vtUntil(ben, 'views', `(l) => l.find((v) => v.id === "${vtView}").scale === 20`);
await ben.waitForSelector(`${vtLeaf('Level 1 plan')}[title$="1:20"]`);
check(vtOldScale !== 20, "the template's scale reaches the view tied to it: Ben's browser lists it at 1:20");
if (vtKernel) {
  await ben.waitForFunction(([sel, was]) => {
    const line = document.querySelector(sel);
    return line && line.getAttribute('stroke-width') !== was;
  }, [vtWall, vtPlain]);
  pass("Ben's plan is drawn again at the new scale, its pens printing as that scale says");
}

// She hides what walls cut in the template, from its own Graphics: both pages lose the walls.
await anna.click(`${vtDialog} [data-act="stacktplgraphics"][data-a="${vtTemplate}"]`);
await anna.waitForSelector(vtField('gfx-category'));
await anna.locator(vtField('gfx-category')).selectOption('100');
await anna.waitForSelector(`${vtDialog} [data-gfx-origin="project"]`);
await anna.locator(vtField('gfx-shown')).uncheck();
await anna.waitForSelector(`${vtDialog} [data-gfx-rule="100"]:has-text("hidden")`);
await vtUntil(ben, `views/${vtView}/graphics`, '(l) => l.rules.some((r) => r.category === 100 && r.cut && r.cut.shown === false)');
if (vtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(vtWall, { state: 'detached' });
  pass("walls hidden in the template leave the plan of the view tied to it, in both browsers");
} else {
  pass("walls hidden in the template: the view tied to it lists the rule in Ben's page");
}

// Ben cannot give the tied view a rule of his own: the server says why, beside his control.
await ben.click('#browser [data-act="stackviewgraphics"]');
await ben.waitForSelector(vtField('gfx-category'));
await ben.locator(vtField('gfx-category')).selectOption('100');
await ben.waitForSelector(`${vtDialog} [data-gfx-origin="category"]`);
await ben.locator(vtField('gfx-halftone')).click();
await ben.waitForSelector(`${vtDialog} [data-problem="graphics:100:cut"]`);
const vtWords = await ben.locator(`${vtDialog} [data-problem="graphics:100:cut"]`).textContent();
check(
  /follows the view template Working plan, which sets its graphics rules: change it in the template, or untie the view first\./.test(vtWords),
  `the tied view refuses a rule of its own, in words: ${vtWords}`,
);
await vtClose(ben);

// She unties the view: it keeps what it showed, and the template can go.
await anna.click(`#dlg .dlg-f [data-act="dgclose"]`);
await anna.waitForSelector('#dlg', { state: 'hidden' });
await anna.click('#browser [data-act="stackviewtemplates"]');
await anna.waitForSelector(`${vtDialog} [data-act="stacktpluntie"]`);
await anna.click(`${vtDialog} [data-act="stacktpluntie"]`);
await ben.waitForFunction(() => !document.querySelector('#browser [data-view-follows]'));
const vtKept = (await asAnna('views')).find((v) => v.id === vtView);
check(vtKept.template === null && vtKept.scale === 20, 'she unties the view: it follows nothing and keeps the scale it showed');
if (vtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(vtWall, { state: 'detached' });
}
await anna.click(`${vtDialog} [data-act="stacktpldelete"][data-a="${vtTemplate}"]`);
await anna.waitForSelector(`${vtDialog} [data-tpl-none]`);
check((await asAnna('view-templates')).length === 0, 'she deletes the template: the server holds none');
await vtClose(anna);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the view templates, matches the server's`);
}

console.log('\n   Room separation lines and area plans');
// Covers: app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs
//   app/tools/architecture/area.js crates/construct-api/src/cloud/areas.rs app/tools/project/views.js
//   crates/construct-views/ crates/construct-api/src/cloud/views.rs server/src/plan.rs
//   crates/construct-drawing/ crates/construct-styles/
// Anna places a room beside Studio A, in the seed building's west half: one open space, so one of
// the two is redundant. She draws a room separation line between them with the Room separation
// tool (two clicks); Ben's browser draws the line and both rooms are enclosed, each tagged with
// its own area, the two adding up to the open space's. She lets go of the line; Ben deletes it and
// the space is one room again, then undoes that, and a fresh load agrees. Then Anna makes an area
// scheme and an area plan of Level 1 from the browser; Ben sees the plan in his list. In it she
// draws three boundary lines of a gross area, 10 m by 6 m, Ben the fourth; Anna places an
// area inside them and both tag it with the server's area (60 m²). Ben deletes his line: the area
// stays, not enclosed; his undo closes it again. A floor plan draws no area and an area plan no
// rooms. Every body either page built agrees with the server's.
{
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:room"]');
await anna.waitForSelector(roomNameField);
await anna.locator(roomNameField).fill('Kitchen');
await anna.locator(roomNameField).press('Enter');
const kitchenClick = await onPlan(anna, 1000, 4000);
await anna.mouse.click(kitchenClick.x, kitchenClick.y);
const kitchenOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'room' && p.el.name === 'Kitchen')?.el.id;
await ben.waitForFunction(kitchenOf);
const kitchenId = await ben.evaluate(kitchenOf);
await anna.keyboard.press('Escape');
const roomView = (id) => asAnna(`filled/${id}`);
// The two rooms are two reads, each its own request: a picture of them is judged only when both
// were read at one point of the log (`head`), so an edit landing between the two reads never gives
// a picture the model never had. Both reads must say their head: two error replies carry none, and
// two missing heads are not one point of the log.
const bothRooms = () => Promise.all([roomView(kitchenId), roomView(roomId)]);
const oneState = (views) => views.every((view) => Number.isInteger(view.head)) && views[0].head === views[1].head;
const loopStates = await until(
  bothRooms,
  (views) => oneState(views) && views.every((view) => view.room),
  'the server tells both rooms',
);
const holder = loopStates.find((view) => view.room.state === 'enclosed');
check(
  holder && loopStates.some((view) => view.room.state === 'redundant'),
  'before the line the two rooms are one open space: one holds the loop, the other is redundant',
);
const openSpace = Number.parseFloat(holder.room.area);

// Anna draws the line from the middle of the south wall to the middle of the north wall.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:room-line"]');
await anna.waitForSelector('#pv-side [data-line-sketch="empty"]');
const lineFrom = await onPlan(anna, 2000, 100);
await anna.mouse.click(lineFrom.x, lineFrom.y);
await anna.waitForSelector('#pv-side [data-line-sketch="open"]');
const lineTo = await onPlan(anna, 2000, 7900);
await anna.mouse.click(lineTo.x, lineTo.y);
const sepLineOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'room_line')?.el.id;
await ben.waitForFunction(sepLineOf);
const sepLineId = await ben.evaluate(sepLineOf);
const sepLine = (id) => `#pv-canvas g.element[data-id="${id}"] line.room-line`;
await ben.waitForSelector(sepLine(sepLineId), { state: 'attached' });
await anna.keyboard.press('Escape');
const bothEnclosed = await until(
  bothRooms,
  (views) => oneState(views) && views.every((view) => view.room?.state === 'enclosed'),
  'the server finds both rooms enclosed once the line is drawn',
);
const [kitchenArea, studioArea] = bothEnclosed.map((view) => view.room.area);
check(kitchenArea !== studioArea, `Anna draws a separation line and the server finds two rooms: ${kitchenArea} and ${studioArea}`);
check(
  Math.abs(Number.parseFloat(kitchenArea) + Number.parseFloat(studioArea) - openSpace) < 0.011,
  `the two rooms add up to the open space they were, ${holder.room.area}`,
);
const roomTagOf = (id, part) => `#pv-canvas g.room-tag[data-room-tag="${id}"] text.${part}`;
const tagIs = (page, selector, text) =>
  page.waitForFunction(([found, want]) => document.querySelector(found)?.textContent === want, [selector, text]);
for (const page of [anna, ben]) {
  await tagIs(page, roomTagOf(kitchenId, 'room-area'), kitchenArea);
  await tagIs(page, roomTagOf(roomId, 'room-area'), studioArea);
}
pass('both browsers tag the two rooms, each with its own area, and draw the separation line between them');
await shot(ben, 'ben-separation-line');

// Anna picks the line and lets go of it by clicking off, so Ben may change it.
const lineMid = await onPlan(anna, 2000, 4000);
await anna.mouse.click(lineMid.x, lineMid.y);
await anna.waitForSelector('#pv-side [data-flat-element]');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), sepLineId);

// Ben picks it and deletes it: one loop again.
const benMid = await onPlan(ben, 2000, 4000);
await ben.mouse.click(benMid.x, benMid.y);
await ben.waitForSelector('#pv-side [data-flat-element]');
await ben.locator('#pv-side [data-key="flat-delete"]').click();
for (const page of [anna, ben]) await page.waitForSelector(sepLine(sepLineId), { state: 'detached' });
const oneLoop = await until(
  bothRooms,
  (views) => oneState(views) && views.some((view) => view.room?.state === 'redundant'),
  'the server finds one of the rooms redundant again once the line is deleted',
);
check(
  oneLoop.find((view) => view.room.state === 'enclosed').room.area === holder.room.area,
  `Ben deletes the line: the open space is one room again, ${holder.room.area}`,
);

// His undo puts the line back, and the two rooms with it.
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'roomline.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await page.waitForSelector(sepLine(sepLineId), { state: 'attached' });
for (const page of [anna, ben]) {
  await tagIs(page, roomTagOf(kitchenId, 'room-area'), kitchenArea);
  await tagIs(page, roomTagOf(roomId, 'room-area'), studioArea);
}
pass("Ben's undo puts the line back, and both browsers show the two rooms again");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

const linesFresh = await signIn('anna');
await linesFresh.waitForSelector(sepLine(sepLineId), { state: 'attached' });
await tagIs(linesFresh, roomTagOf(kitchenId, 'room-area'), kitchenArea);
await tagIs(linesFresh, roomTagOf(roomId, 'room-area'), studioArea);
pass('a fresh load draws the line and tags the same two rooms');
await linesFresh.context().close();

// Anna makes an area scheme and an area plan of Level 1, from the browser's Area plans part.
await anna.waitForSelector('#browser [data-key="new-scheme-name"]');
await anna.locator('#browser [data-key="new-scheme-name"]').fill('Gross');
await anna.locator('#browser [data-key="new-scheme-measure"]').selectOption('gross');
await anna.click('#browser [data-act="stacknewscheme"]');
await anna.waitForSelector('#browser [data-key="new-areaplan-name"]');
await anna.locator('#browser [data-key="new-areaplan-name"]').fill('Level 1 gross');
await anna.click('#browser [data-act="stacknewareaplan"]');
const areaPlanLeaf = viewLeaf('Level 1 gross');
await anna.waitForSelector(areaPlanLeaf);
await ben.waitForSelector(areaPlanLeaf);
const schemes = await asAnna('areas');
check(
  schemes.schemes.length === 1 && schemes.schemes[0].name === 'Gross' && schemes.schemes[0].measure === 'gross' && schemes.schemes[0].next_number === '1',
  'the server lists the gross scheme, with 1 the next area number',
);
const plans = await asAnna('views');
check(
  plans.some((view) => view.kind === 'area_plan' && view.name === 'Level 1 gross' && view.scheme === schemes.schemes[0].id),
  "Anna's area plan is in the server's list of views, of the gross scheme",
);
pass("Anna makes an area scheme and an area plan, and Ben's list shows the plan");
await anna.click(areaPlanLeaf);
await ben.click(areaPlanLeaf);
await anna.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
await ben.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
for (const page of [anna, ben]) {
  check((await page.locator('#pv-canvas g.room-tag').count()) === 0, 'an area plan draws no rooms');
  check((await page.locator('#pv-canvas line.room-line').count()) === 0, 'an area plan draws no room separation lines');
}

// Anna draws three boundary lines of a 10 m by 6 m rectangle inside the building's footprint.
const boundaryLines = () => [...window.spare.elements.values()].filter((p) => p.el.kind === 'area_line').length;
const drawBoundary = async (page, from, to, count) => {
  const a = await onPlan(page, ...from);
  await page.mouse.click(a.x, a.y);
  const b = await onPlan(page, ...to);
  await page.mouse.click(b.x, b.y);
  await anna.waitForFunction((n) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'area_line').length === n, count);
  await ben.waitForFunction((n) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'area_line').length === n, count);
};
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:area-line"]');
await anna.waitForSelector('#pv-side [data-line-sketch="empty"]');
await drawBoundary(anna, [1000, 1000], [11000, 1000], 1);
await drawBoundary(anna, [11000, 1000], [11000, 7000], 2);
await drawBoundary(anna, [11000, 7000], [1000, 7000], 3);
await anna.keyboard.press('Escape');
// Ben draws the fourth, closing the loop, and the line is his own.
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:area-line"]');
await ben.waitForSelector('#pv-side [data-line-sketch="empty"]');
await drawBoundary(ben, [1000, 7000], [1000, 1000], 4);
await ben.keyboard.press('Escape');
const areaLineIds = await ben.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'area_line').map((p) => p.el.id));
for (const page of [anna, ben]) {
  check((await page.locator('#pv-canvas line.area-line').count()) === 4, 'the area plan draws the four boundary lines');
}
pass('Anna draws three area boundary lines and Ben the fourth, and both plans draw all four');

// Anna places an area inside the loop.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:area"]');
const areaNameField = '#pv-side input[data-key="area-tool-name"]';
const areaNumberField = '#pv-side input[data-key="area-tool-number"]';
await anna.waitForSelector(`${areaNumberField}[value="1"]`);
await anna.locator(areaNameField).fill('Level 1 gross');
await anna.locator(areaNameField).press('Enter');
const areaClick = await onPlan(anna, 3000, 2000);
await anna.mouse.click(areaClick.x, areaClick.y);
const areaOf = () => [...window.spare.elements.values()].find((p) => p.el.kind === 'area')?.el.id;
await ben.waitForFunction(areaOf);
const areaId = await ben.evaluate(areaOf);
await anna.keyboard.press('Escape');
const areaTag = (id, part) => `#pv-canvas g.area-tag[data-area-tag="${id}"] text.${part}`;
const grossView = await until(
  () => asAnna(`filled/${areaId}`),
  (view) => view.area?.state === 'enclosed' && view.area.area,
  'the server finds the area enclosed by its four boundary lines',
);
check(Number.parseFloat(grossView.area.area) === 60, `the server gives the gross area, 10 m by 6 m: ${grossView.area.area}`);
for (const page of [anna, ben]) {
  await tagIs(page, areaTag(areaId, 'area-area'), grossView.area.area);
  await tagIs(page, areaTag(areaId, 'area-name'), 'Level 1 gross');
  await tagIs(page, areaTag(areaId, 'area-number'), '1');
}
pass("Anna places an area inside the lines, and both browsers tag it with its name, number and the server's area");
await shot(ben, 'ben-area-plan');

// Ben deletes the line he drew: the area stays, not enclosed; his undo closes it again.
const benLine = await ben.evaluate(() => {
  const mine = [...window.spare.elements.values()].filter((p) => p.el.kind === 'area_line');
  return mine.find((p) => p.el.recipe.args.to[0] === p.el.recipe.args.from[0] && p.el.recipe.args.from[0] === 'length:q0:6400000')?.el.id;
});
check(Boolean(benLine) && areaLineIds.includes(benLine), "Ben's line is the west one, at x = 1 m");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const benPick = await onPlan(ben, 1000, 4000);
await ben.mouse.click(benPick.x, benPick.y);
await ben.waitForSelector('#pv-side [data-flat-element]');
await ben.locator('#pv-side [data-key="flat-delete"]').click();
for (const page of [anna, ben]) await tagIs(page, areaTag(areaId, 'area-state'), 'Not enclosed');
const openArea = await until(
  () => asAnna(`filled/${areaId}`),
  (view) => view.area?.state === 'not enclosed',
  'the server says the area is not enclosed',
);
check(!openArea.area.area, `Ben deletes his line: the server says "${openArea.area.words}", and gives no area`);
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'arealine.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await tagIs(page, areaTag(areaId, 'area-area'), grossView.area.area);
pass("Ben's undo puts the line back, and both browsers show the area enclosed again, as it was");

// A floor plan draws the rooms and the separation line and no area; the area plan again draws the area.
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
for (const page of [anna, ben]) {
  await page.waitForSelector(sepLine(sepLineId), { state: 'attached' });
  check((await page.locator('#pv-canvas g.area-tag').count()) === 0, 'a floor plan draws no area');
  check((await page.locator('#pv-canvas line.area-line').count()) === 0, 'a floor plan draws no area boundary line');
}
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the lines and the area included, matches the server's`);
}
}
console.log('\n   Schedules: grouping, totals, formulas, edits in a cell, and a schedule on a sheet');
// Covers: app/tools/project/schedules.js crates/construct-schedules/
//   crates/construct-api/src/cloud/schedules.rs crates/construct-sheets/
//   crates/construct-api/src/cloud/sheets.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs
// Ben makes a door schedule. Anna sets every door's sill height, so she holds the doors and Ben
// touches only the schedule. Ben groups the doors by sill height with a header and a footer, totals
// the sills (sum and greatest) and the grand total, adds a calculated field (twice the sill, a
// formula with a unit) and is refused a formula with a wrong unit in the server's words, then turns
// off "itemize every instance" and equal rows fold into one with a count. Anna double-clicks a sill
// in the table and types a new value: it goes back to the door, and Ben's table, his totals and his
// model show it. Ben, straight after, is told Anna is working on that door; a calculated value is
// refused in words when Anna tries to type into it; Anna's undo puts the sill back in both. Ben
// places the schedule on a sheet and its drawing follows the doors.
const dlDoors = await anna.evaluate(() =>
  [...window.spare.elements.values()].filter((p) => p.el.kind === 'door').map((p) => ({ id: p.el.id, name: p.el.name })).sort((a, b) => (a.id < b.id ? -1 : 1)),
);
check(dlDoors.length >= 3, `the model has ${dlDoors.length} doors`);
const dlPattern = [900, 100, 900, 1200, 900];
const dlSill = new Map(dlDoors.map((d, n) => [d.id, dlPattern[n % dlPattern.length]]));
await anna.evaluate(
  ({ ids, values }) => {
    ids.forEach((id, n) => window.spare.edit('element.param', { element: id, parameter: 'P-sill', value: `${values[n % values.length]} mm` }));
  },
  { ids: dlDoors.map((d) => d.id), values: dlPattern },
);
await anna.waitForFunction(() => window.spare.pending.length === 0);
for (const [id, sill] of dlSill) {
  await ben.waitForFunction(([door, mm]) => window.spare.elements.get(door)?.el.props['P-sill'] === `length:q0:${mm * 6400}`, [id, sill]);
}
pass("Anna sets every door's sill height; Ben's page has them");

await ben.locator('#browser [data-key="new-schedule-name"]').fill('Door list');
await ben.locator('#browser [data-key="new-schedule-category"]').selectOption({ label: 'Doors' });
await ben.locator('#browser [data-act="stacknewschedule"]').click();
await anna.waitForSelector(scheduleLeaf('Door list'));
await ben.waitForSelector(table);
const dlId = (await asAnna('schedules')).find((s) => s.name === 'Door list').id;
await addField('Sill height');
await headings(ben, 'Name|Sill height');
// The model also holds doors placed from families, with no sill of their own: the table lists the
// doors that have one.
await ben.locator('#stack-sched [data-key="sched-filter-field"]').selectOption({ label: 'Sill height' });
await ben.locator('#stack-sched [data-key="sched-filter-is"]').selectOption({ value: 'greater' });
await ben.locator('#stack-sched [data-key="sched-filter-value"]').fill('0 mm');
await ben.locator('#stack-sched [data-key="sched-filter-value"]').press('Enter');
await ben.waitForSelector('#stack-sched [data-filter-row]');

// What the open table is, item by item: a header, a row (with its count), a footer.
const dlShape = (page) =>
  page
    .locator(`${table} tbody tr`)
    .evaluateAll((trs) =>
      trs.map((tr) =>
        tr.classList.contains('sched-head')
          ? `H ${tr.textContent}`
          : tr.classList.contains('sched-foot')
            ? `F ${[...tr.children].map((td) => td.textContent).join('|')}`
            : `R ${tr.dataset.row} x${tr.querySelector('.sched-count')?.textContent ?? 1}`,
      ),
    )
    .catch(() => null);
const dlShapeIs = async (page, want, label) => {
  for (let tries = 0; tries < 100; tries += 1) {
    const found = await dlShape(page);
    if (found && JSON.stringify(found) === JSON.stringify(want)) {
      pass(label);
      return;
    }
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}: the table was ${JSON.stringify(await dlShape(page))}, wanted ${JSON.stringify(want)}`);
};
// The groups of doors by sill, each with its doors in ID order, as the table should show them.
const dlGroups = () => {
  const by = new Map();
  for (const d of dlDoors) by.set(dlSill.get(d.id), [...(by.get(dlSill.get(d.id)) ?? []), d.id]);
  return [...by.entries()].sort((a, b) => a[0] - b[0]);
};
const dlSum = (ids) => ids.reduce((total, id) => total + dlSill.get(id), 0);

// Group by sill height, up, with a header and a footer.
await sortBy('Sill height', 'ascending');
await ben.waitForSelector('#stack-sched [data-key="sched-sort-header:0"]');
await ben.locator('#stack-sched [data-key="sched-sort-header:0"]').check();
await ben.waitForSelector('#stack-sched [data-key="sched-sort-footer:0"]');
await ben.locator('#stack-sched [data-key="sched-sort-footer:0"]').check();
const dlGrouped = () =>
  dlGroups().flatMap(([sill, ids]) => [`H Sill height: ${sill} mm`, ...ids.map((id) => `R ${id} x1`), `F Sill height: ${sill} mm (${ids.length})|`]);
await dlShapeIs(ben, dlGrouped(), 'Ben groups the doors by sill height: a header, the doors and a footer for each group');
await anna.click(scheduleLeaf('Door list'));
await anna.waitForSelector(table);
await dlShapeIs(anna, dlGrouped(), "Anna's table is grouped the same way");
const dlHeld = (await asAnna(`schedules/${dlId}`)).schedule.sorting;
check(dlHeld.length === 1 && dlHeld[0].header && dlHeld[0].footer, 'the server holds the grouping as a header and a footer on the sort key');

// Totals: the sum and the greatest of the sills for each group, and a grand total, worked by hand.
const dlTotal = async (kind) => {
  await ben.locator('#stack-sched [data-key="sched-total-field"]').selectOption({ label: 'Sill height' });
  await ben.locator('#stack-sched [data-key="sched-total-kind"]').selectOption({ value: kind });
  await ben.locator('#stack-sched [data-act="stackschedtotaladd"]').click();
};
await dlTotal('sum');
await ben.waitForSelector('#stack-sched [data-total-row$=":sum"]');
await dlTotal('max');
await ben.waitForSelector('#stack-sched [data-total-row$=":max"]');
await ben.locator('#stack-sched [data-key="sched-grand"]').check();
const dlTotalled = () => [
  ...dlGroups().flatMap(([sill, ids]) => [
    `H Sill height: ${sill} mm`,
    ...ids.map((id) => `R ${id} x1`),
    `F Sill height: ${sill} mm (${ids.length})|sum: ${sill * ids.length} mm  max: ${sill} mm`,
  ]),
  `F Grand total (${dlDoors.length})|sum: ${dlSum(dlDoors.map((d) => d.id))} mm  max: ${Math.max(...dlSill.values())} mm`,
];
await dlShapeIs(ben, dlTotalled(), `each footer and the grand total hold the sum and greatest sill (${dlSum(dlDoors.map((d) => d.id))} mm in all)`);
await dlShapeIs(anna, dlTotalled(), "Anna's table has the same totals");
const dlGrand = (await asAnna(`schedules/${dlId}`)).grand;
check(
  dlGrand.elements === dlDoors.length && dlGrand.totals.find((t) => t.total === 'sum').value === `length:q0:${dlSum(dlDoors.map((d) => d.id)) * 6400}`,
  "the server's grand total is the exact sum, in grid steps",
);
await shot(ben, 'ben-door-totals');

// A sum of text is refused in the server's words, in the Totals part.
await ben.locator('#stack-sched [data-key="sched-total-field"]').selectOption({ label: 'Name' });
await ben.locator('#stack-sched [data-key="sched-total-kind"]').selectOption({ value: 'sum' });
await ben.locator('#stack-sched [data-act="stackschedtotaladd"]').click();
const dlTotalsWhere = `#stack-sched [data-problem="sched-totals:${dlId}"]`;
await ben.waitForSelector(dlTotalsWhere);
check(/Name holds text/.test(await ben.locator(dlTotalsWhere).textContent()), 'a sum of names is refused in words');

// A calculated field: twice the sill. A wrong unit is refused in words.
await ben.locator('#stack-sched [data-key="sched-calc-name"]').fill('Bad');
await ben.locator('#stack-sched [data-key="sched-calc-formula"]').fill('Sill_height + 2');
await ben.locator('#stack-sched [data-act="stackschedcalcadd"]').click();
const dlCalcWhere = `#stack-sched [data-problem="sched-calculated:${dlId}"]`;
await ben.waitForSelector(dlCalcWhere);
const dlCalcWords = await ben.locator(dlCalcWhere).textContent();
check(/Bad/.test(dlCalcWords) && /unit/.test(dlCalcWords), `a formula with a wrong unit is refused in words: "${dlCalcWords}"`);
await ben.locator('#stack-sched [data-key="sched-calc-name"]').fill('Bad');
await ben.locator('#stack-sched [data-key="sched-calc-formula"]').fill('Sill_height * Depth');
await ben.locator('#stack-sched [data-act="stackschedcalcadd"]').click();
await ben.waitForFunction((where) => /no field called Depth/.test(document.querySelector(where)?.textContent ?? ''), dlCalcWhere);
pass('and a field that is not there is named');
check((await asAnna(`schedules/${dlId}`)).schedule.calculated.length === 0, 'the refused formulas changed nothing');
await ben.locator('#stack-sched [data-key="sched-calc-name"]').fill('Double sill');
await ben.locator('#stack-sched [data-key="sched-calc-formula"]').fill('Sill_height * 2');
await ben.locator('#stack-sched [data-act="stackschedcalcadd"]').click();
await ben.waitForSelector('#stack-sched [data-calc-row="Double sill"]');
await ben.locator('#stack-sched [data-key="sched-add-field"]').selectOption({ label: 'Double sill' });
await ben.locator('#stack-sched [data-act="stackschedfieldadd"]').click();
await headings(ben, 'Name|Sill height|Double sill');
const dlCells = (page, id) => page.locator(`${table} tr[data-row="${id}"] td`).allTextContents();
const dlFirst = dlDoors[0].id;
await ben.waitForFunction(
  ([id, want]) => [...document.querySelectorAll(`#stack-sched tr[data-row="${id}"] td`)].map((td) => td.textContent).join('|') === want,
  [dlFirst, `${dlDoors[0].name}|${dlSill.get(dlFirst)} mm|${dlSill.get(dlFirst) * 2} mm`],
);
pass('the calculated field is the sill times two, with its unit, for every door');
check((await asAnna(`schedules/${dlId}`)).schedule.calculated[0].formula === 'Sill_height * 2', "the server holds the formula in the formula language's one spelling");

// Itemize every instance off: no names, so doors with the same sill fold into one row with a count.
await ben.locator('#stack-sched [data-field-row="name"] [data-act="stackschedfieldoff"]').click();
await headings(ben, 'Sill height|Double sill');
await ben.locator('#stack-sched [data-key="sched-itemize"]').uncheck();
await ben.waitForSelector(`${table} th[data-field="count"]`);
// With the name gone, the first column is the sill: its totals share the footer's first cell with
// the label, and the folded table has a count column after the two.
const dlFootTotals = (sill, n) => `sum: ${sill * n} mm  max: ${sill} mm`;
const dlGrandTotals = () => `sum: ${dlSum(dlDoors.map((d) => d.id))} mm  max: ${Math.max(...dlSill.values())} mm`;
const dlFolded = () => [
  ...dlGroups().flatMap(([sill, ids]) => [
    `H Sill height: ${sill} mm`,
    `R ${ids[0]} x${ids.length}`,
    `F Sill height: ${sill} mm (${ids.length})  ${dlFootTotals(sill, ids.length)}||`,
  ]),
  `F Grand total (${dlDoors.length})  ${dlGrandTotals()}||`,
];
await dlShapeIs(ben, dlFolded(), 'with every instance off, doors with the same sill are one row with a count, and the totals still count every door');
await dlShapeIs(anna, dlFolded(), "Anna's table folds the same way");
await ben.locator('#stack-sched [data-key="sched-itemize"]').check();
await ben.waitForFunction(() => !document.querySelector('#stack-sched th[data-field="count"]'));
const dlItemized = () => [
  ...dlGroups().flatMap(([sill, ids]) => [
    `H Sill height: ${sill} mm`,
    ...ids.map((id) => `R ${id} x1`),
    `F Sill height: ${sill} mm (${ids.length})  ${dlFootTotals(sill, ids.length)}|`,
  ]),
  `F Grand total (${dlDoors.length})  ${dlGrandTotals()}|`,
];
await dlShapeIs(ben, dlItemized(), 'itemizing again gives a row for every door');

// Anna types a new sill into the table: double-click, type, Enter. It goes back to the door.
const dlTarget = dlDoors.find((d) => dlSill.get(d.id) === 100).id;
const dlCell = (page, id, field) => page.locator(`${table} td[data-cell="${field}"][data-element="${id}"]`);
await dlCell(anna, dlTarget, 'parameter:P-sill').dblclick();
await anna.waitForSelector('#stack-sched [data-key="sched-cell"]');
await anna.locator('#stack-sched [data-key="sched-cell"]').fill('250 mm');
await anna.locator('#stack-sched [data-key="sched-cell"]').press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['P-sill'] === 'length:q0:1600000', dlTarget);
check(
  (await asAnna(`parameters/${dlTarget}`)).parameters.find((p) => p.id === 'P-sill').shown === '250 mm',
  "the sill went back to the door: the server's own record of it reads 250 mm",
);
pass("Ben's model has the door's new sill");
dlSill.set(dlTarget, 250);
await dlShapeIs(ben, dlGroupedWith(), "Ben's table shows the new sill, the doors regrouped and the totals worked again");
await dlShapeIs(anna, dlGroupedWith(), "Anna's table shows the same");
function dlGroupedWith() {
  return dlItemized();
}
await ben.waitForFunction(
  ([id, want]) => [...document.querySelectorAll(`#stack-sched tr[data-row="${id}"] td`)].map((td) => td.textContent).join('|') === want,
  [dlTarget, '250 mm|500 mm'],
);
pass('and the calculated field follows: 500 mm');

// Ben, straight after, is turned away: Anna is working on that door.
await dlCell(ben, dlTarget, 'parameter:P-sill').dblclick();
await ben.waitForSelector('#stack-sched [data-key="sched-cell"]');
await ben.locator('#stack-sched [data-key="sched-cell"]').fill('300 mm');
await ben.locator('#stack-sched [data-key="sched-cell"]').press('Enter');
const dlCellWhere = `#stack-sched [data-problem="sched-cell:${dlId}"]`;
await ben.waitForSelector(dlCellWhere);
check(/Anna is working on this/.test(await ben.locator(dlCellWhere).textContent()), "Ben typing into the door Anna just changed is told Anna is working on it, where he typed");
check((await asAnna(`parameters/${dlTarget}`)).parameters.find((p) => p.id === 'P-sill').shown === '250 mm', 'and nothing changed');
await ben.locator('#stack-sched [data-key="sched-cell"]').press('Escape');
await ben.waitForFunction(() => !document.querySelector('#stack-sched [data-key="sched-cell"]'));

// A calculated value is read-only: Anna's double-click is refused in words and offers no input.
await dlCell(anna, dlTarget, 'calculated:Double sill').dblclick();
const dlAnnaWhere = `#stack-sched [data-problem="sched-cell:${dlId}"]`;
await anna.waitForSelector(dlAnnaWhere);
const dlWords = await anna.locator(dlAnnaWhere).textContent();
check(/Double sill cannot be edited here/.test(dlWords) && /worked out from other fields/.test(dlWords), `a calculated value is refused in words: "${dlWords}"`);
check((await anna.locator('#stack-sched [data-key="sched-cell"]').count()) === 0, 'and no input is offered');

// Anna's undo puts the sill back, in both browsers; the dialog's scrim covers the quick buttons.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'schedule.cell');
await closeScheduleOf(anna);
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['P-sill'] === 'length:q0:640000', dlTarget);
dlSill.set(dlTarget, 100);
await dlShapeIs(ben, dlGroupedWith(), "Anna's one undo puts the door's sill back: Ben's table is as it was");
check((await asAnna(`parameters/${dlTarget}`)).parameters.find((p) => p.id === 'P-sill').shown === '100 mm', 'and the door reads 100 mm');
await anna.click(scheduleLeaf('Door list'));
await anna.waitForSelector(table);

// The schedule on a sheet: Ben makes a sheet and places the schedule; the drawing is the live table.
await ben.evaluate(() => window.spare.edit('sheet.create', { sheet: 'SH-DL', number: 'A-901', name: 'Door sheet' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
await ben.waitForSelector('#stack-sched [data-key="sched-sheet"]');
await ben.locator('#stack-sched [data-key="sched-sheet"]').selectOption({ label: 'A-901 Door sheet' });
await ben.locator('#stack-sched [data-act="stackschedplace"]').click();
const dlDrawing = (page) => page.locator('#stack-sched svg[data-sheet-preview] text').allTextContents().catch(() => []);
const dlDrawn = async (page, want, label) => {
  for (let tries = 0; tries < 100; tries += 1) {
    const found = await dlDrawing(page);
    if (want.every((text) => found.includes(text))) {
      pass(label);
      return;
    }
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}: the drawing had ${JSON.stringify(await dlDrawing(page))}, wanted ${JSON.stringify(want)}`);
};
await dlDrawn(ben, ['Door list', 'Sill height', 'Double sill', '100 mm', '200 mm'], 'Ben places the schedule on the sheet: its drawing is the table, with the sills');
check(
  (await dlDrawing(ben)).some((text) => text.startsWith(`Grand total (${dlDoors.length})  sum: ${dlSum(dlDoors.map((d) => d.id))} mm`)),
  "and the grand total, worked out from every door's sill",
);
await dlDrawn(anna, ['Door list', '100 mm', '200 mm'], "Anna's dialog shows the schedule on the sheet too");
check(
  (await asAnna(`sheets/SH-DL`)).schedules.length === 1 && (await asAnna('schedules')).find((s) => s.id === dlId).placements.length === 1,
  "the server's sheet lists the placed schedule, drawn from its live table",
);
await shot(ben, 'ben-schedule-on-sheet');
// A door changes: the drawing on the sheet follows, with no one asking for it.
await dlCell(anna, dlTarget, 'parameter:P-sill').dblclick();
await anna.locator('#stack-sched [data-key="sched-cell"]').fill('400 mm');
await anna.locator('#stack-sched [data-key="sched-cell"]').press('Enter');
await dlDrawn(ben, ['400 mm', '800 mm'], "Anna changes a sill and the drawing on Ben's sheet shows 400 mm and 800 mm");
await dlDrawn(anna, ['400 mm', '800 mm'], 'and on her own');
// Ben takes it off the sheet.
await ben.locator('#stack-sched [data-act="stackschedunplace"]').click();
await ben.waitForFunction(() => !document.querySelector('#stack-sched svg[data-sheet-preview]'));
await anna.waitForFunction(() => !document.querySelector('#stack-sched svg[data-sheet-preview]'));
check((await asAnna('sheets/SH-DL')).schedules.length === 0, 'Ben takes the schedule off the sheet: it is gone for both');

// A fresh load agrees: the same schedule, the same grouped table.
dlSill.set(dlTarget, 400);
const dlFresh = await signIn('anna');
await dlFresh.waitForSelector(scheduleLeaf('Door list'));
await dlFresh.click(scheduleLeaf('Door list'));
await dlFresh.waitForSelector(table);
await dlShapeIs(dlFresh, dlGroupedWith(), 'a fresh load gives the same grouped table, with the totals');
await dlFresh.context().close();
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, after the door schedule, matches the server's`);
}
// The schedule dialog is closed in both browsers, so the section after this one starts on the plan
// (this section was its branch's last; its dialog's scrim would cover the next one's first click).
for (const page of [anna, ben]) {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
}

console.log('\n   Floors, shape-edited');
// Covers: app/tools/architecture/floor.js crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs
//   crates/construct-api/src/cloud/floors/ crates/construct-regen/src/slabs.rs
//   crates/construct-regen/src/floor_plan.rs app/tools/architecture/floor-shape.js app/core/undo.js
//   crates/construct-api/src/cloud/undo.rs
// Anna draws a plain floor, 3 m by 1.8 m, of the screed over concrete type, picks it, types a height
// of -20 mm and clicks the middle of the floor: a waste. Both plans draw the point with its height
// and the creases the server's triangles make (four falls, so eight lines), and both browsers hold
// the body as it was built, deepest under the waste (every layer follows the top, measured
// square to its four falls: 200 mm x sqrt(1 + (1/2025 + 1/5625) / 2) under every corner, rounded
// once to 1,280,215 steps, so 220.0336 mm deep, boxed to -221 mm and shown to the document's whole
// millimetres as -220 mm). The server's
// rows give its lowest and highest points. She makes the screed the type's variable layer: the
// bottom is flat again, 200 mm down, and the screed's volume is 5.4 m2 x 50 mm less the 0.036 m3 the
// waste takes, 0.234 m3 (shown to two places, 0.23 m3). A point off the floor is turned back in the
// server's words. Her undo and redo of the variable layer are seen in both browsers; she takes the
// variable layer off again, resets the shape and undoes that, each seen in both, and deletes the
// floor, so the plan ends as it began. Ben only reads, so no claim of his is in her way.
await floorHome(anna);
await floorHome(ben);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor"]');
await anna.locator(floorTypeField).selectOption({ label: 'Concrete 150, 50 screed' });
await anna.waitForSelector('#pv-side [data-floor-layers="floor-concrete-150-screed-50"]');
const fsCorners = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
const fsKnown = await ben.evaluate(() => [...window.spare.elements.keys()]);
await floorClicks(anna, [...fsCorners, fsCorners[0]]);
await anna.waitForSelector('#pv-side [data-floor-sketch="closed"]');
await anna.keyboard.press('Enter');
await anna.waitForSelector('#pv-side [data-floor-sketch="empty"]');
const fsOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'floor' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(fsOf, fsKnown);
const fsId = await ben.evaluate(fsOf, fsKnown);
check(Boolean(fsId), 'Anna draws a plain floor, 3 m by 1.8 m, and Ben has it');
await anna.keyboard.press('Escape');
await slPick(anna, fsId, 7600, -1900);
await anna.waitForSelector('#pv-side [data-floor-top-part]');
check((await anna.locator('#pv-side [data-floor-top-now]').textContent()) === 'Plain', "Anna's palette says the floor's top is plain");
await anna.locator('#pv-side input[data-key="floor-top-height"]').fill('-20 mm');
await anna.locator('#pv-side input[data-key="floor-top-height"]').press('Enter');
await anna.click('#pv-side [data-key="floor-top-point"]');
await anna.waitForSelector('#pv-side [data-floor-pick="point"]');
const fsWaste = await onPlan(anna, 8500, -1400);
await anna.mouse.click(fsWaste.x, fsWaste.y);
const fsPoint = (id) => `[data-floor-top="${id}"] [data-floor-top-point="p0"]`;
const fsBody = ([id, low]) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === low && window.spare.elements.get(id).shape.bounds.max[2] === 0;
const fsCreases = (id) => document.querySelectorAll(`[data-floor-top="${id}"] line.floor-top-crease`).length === 8;
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(fsPoint(fsId), { state: 'attached' });
  await page.waitForFunction(fsBody, [fsId, -221]);
  await page.waitForFunction(fsCreases, fsId);
  const label = await page.locator(`${fsPoint(fsId)} text`).textContent();
  check(label === '-20 mm', `${who}'s plan draws the waste with its height, ${label}, and its four falls, and holds the body 220.0336 mm deep under it, boxed to 221 mm`);
}
pass("Anna's waste lowers the floor's top, and Ben sees the new top");
const fsRows = await until(
  () => slAsBen(`parameters/${fsId}`),
  (view) => slRead(view, 'floor.lowest') === '-220 mm',
  'the server works out the edited top',
);
check(
  slRead(fsRows, 'floor.highest') === '0 mm' && slRead(fsRows, 'floor.layer-1.volume') === '0.27 m³',
  `the server gives the floor's highest point, ${slRead(fsRows, 'floor.highest')}, and the screed following the top keeps its volume, ${slRead(fsRows, 'floor.layer-1.volume')}`,
);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="floor.lowest"]')?.textContent === '-220 mm');
check(
  (await anna.locator('#pv-side [data-floor-top-now]').textContent()) === '1 point, 0 split lines',
  "Anna's palette lists the point, read from the record",
);
await shot(ben, 'ben-floor-waste');

// The screed made the type's variable layer: the bottom is flat, the screed thinner at the waste.
await anna.locator('#pv-side select[data-key="floor-top-variable"]').selectOption('0');
for (const page of [anna, ben]) await page.waitForFunction(fsBody, [fsId, -200]);
const fsVariable = await until(
  () => slAsBen(`parameters/${fsId}`),
  (view) => slRead(view, 'floor.lowest') === '-200 mm',
  'the server reads the variable screed',
);
check(
  slRead(fsVariable, 'floor.layer-1.volume') === '0.23 m³' && slRead(fsVariable, 'floor.layer-2.volume') === '0.81 m³',
  `with the screed variable the bottom stays flat and the screed fills to it, ${slRead(fsVariable, 'floor.layer-1.volume')}, over the concrete's ${slRead(fsVariable, 'floor.layer-2.volume')}`,
);

// A point off the floor: turned back in the server's words, nothing changed.
await anna.click('#pv-side [data-key="floor-top-point"]');
await anna.waitForSelector('#pv-side [data-floor-pick="point"]');
const fsOff = await onPlan(anna, 12000, -1400);
await anna.mouse.click(fsOff.x, fsOff.y);
await anna.waitForSelector('#pv-side [data-problem="floor-top"]');
const fsRefusal = await anna.locator('#pv-side [data-problem="floor-top"]').textContent();
check(
  fsRefusal === `${fsId}'s shape: point p1 is not on the floor: it is outside it or in a hole`,
  `a point off the floor is turned back in the server's words: ${fsRefusal}`,
);

// Her undo and redo of the variable layer.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.type.layers');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForFunction(fsBody, [fsId, -221]);
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForFunction(fsBody, [fsId, -200]);
pass("Anna's undo puts every layer back to following the top, and her redo makes the screed variable again, in both browsers");
await anna.locator('#pv-side select[data-key="floor-top-variable"]').selectOption('');
for (const page of [anna, ben]) await page.waitForFunction(fsBody, [fsId, -221]);

// Reset shape, and its undo.
await anna.click('#pv-side [data-key="floor-top-reset"]');
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => !document.querySelector(`[data-floor-top="${id}"]`) && !window.spare.elements.get(id)?.el.recipe.args.top, fsId);
}
pass("Anna's reset takes the shape off, in both browsers");
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.shape.reset');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForSelector(fsPoint(fsId), { state: 'attached' });
pass('and her undo puts the waste back, in both browsers');
// An edge lowered by its own row, once: a point at each end of it, 5 mm down, in both browsers.
const fsEdge = anna.locator('#pv-side input[data-key^="floor-top-edge-"]').first();
await fsEdge.fill('-5 mm');
await fsEdge.press('Enter');
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 3, fsId);
}
check(
  (await ben.evaluate((id) => window.spare.elements.get(id).el.recipe.args.top.points.filter((p) => p.height === `length:q0:${-5 * 6400}`).length, fsId)) === 2,
  "Anna lowers one edge of the floor 5 mm in its row: both records hold a point at each end of it, 5 mm down",
);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
  check(mismatched.length === 0, `every body ${name}'s page built, the shape-edited floor included, matches the server's`);
}

// The floor deleted: the plan ends as it began.
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), fsId);
pass('Anna deletes her floor, and it is gone from both plans');
console.log('\n   Report a problem, with a replay');
// Covers: app/tools/help/report.js server/src/report.rs server/src/replay.rs crates/construct-report/
// Anna types a weight where Ben's length parameter goes, as Ben did earlier; the page offers a report
// beside the server's refusal, on the spot. She sees every part before it is sent, leaves her
// browser's name out, and sends it; the server keeps it under its own number and replays its edits
// into an empty project, which turns the same edit back in the same words. Ben cannot read it.
// Escape leaves any tool, then lets go of any selection.
await anna.keyboard.press('Escape');
await anna.keyboard.press('Escape');
await anna.click('#browser [data-act="view"][data-a="l1"]');
await anna.waitForSelector('g.element[data-id="D-103"]');
const reportDoor = await box(anna, 'D-103');
await anna.mouse.click(reportDoor.x + reportDoor.width / 2, reportDoor.y + reportDoor.height / 2);
const reportSill = '#pv-side input[data-chg="stackparam"][data-a="P-sill"]';
await anna.waitForSelector(reportSill);
await anna.locator(reportSill).fill('3 kg');
await anna.locator(reportSill).press('Enter');
await anna.waitForSelector('#toast [data-act="stackreport"]');
check(
  (await anna.locator('#toast-m').textContent()).includes('Sill height'),
  "the server's refusal is shown with Send a report beside it",
);
await anna.click('#toast [data-act="stackreport"]');
await anna.waitForSelector('#dlg input[data-report-part="edits"]');
const reportDraft = await anna.evaluate(() => window.spare.reportDraft);
check(
  reportDraft.failure.code === 'refused.element.param' &&
    reportDraft.elements.some((part) => part.id === 'D-103') &&
    reportDraft.edits.at(-1).cmd === 'element.param' &&
    reportDraft.edits.every((step) => step.by === 'sender' || /^other-\d+$/.test(step.by)),
  'every part is shown first: what went wrong, the door, and the edits that touched it by stand-ins, the turned-back one last',
);
await anna.locator('#dlg input[data-report-part="browser"]').uncheck();
await anna.click('#dlg [data-act="stackreportsend"]');
await anna.waitForSelector('#dlg [data-report-number]');
const reportNumber = Number(await anna.locator('#dlg [data-report-number]').getAttribute('data-report-number'));
const reportKept = await anna.evaluate((n) => fetch(`/api/reports/${n}`).then((r) => r.json()), reportNumber);
check(
  reportKept.state === 'reproduced' &&
    reportKept.replay.reproduced &&
    reportKept.replay.code === 'refused.element.param' &&
    reportKept.replay.words === reportKept.report.failure.words,
  "the server's replay of its edits, in an empty project, turns the same edit back in the same words",
);
check(
  reportKept.report.browser === undefined && reportKept.report.failure.code === 'refused.element.param',
  'the part Anna left out was not sent',
);
check(
  (await anna.locator('#dlg [data-report-state]').textContent()) === 'Reproduced',
  'and Anna sees it reproduced',
);
const reportForBen = await ben.evaluate((n) => fetch(`/api/reports/${n}`).then((r) => r.status), reportNumber);
check(reportForBen === 404, "Ben cannot read Anna's report");
await shot(anna, 'anna-report');
await anna.click('#dlg [data-act="dgclose"]');
await anna.keyboard.press('Escape');
console.log('\n   Move, copy, rotate, mirror and array');
// Covers: app/tools/modify/ crates/construct-modify/ crates/construct-api/src/cloud/modify.rs
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/undo.js
//   crates/construct-api/src/cloud/undo.rs
// Anna draws a wall in clear ground at the right of the plan and puts a door in it. She turns the wall
// by 30 degrees about its start, typing the angle, and the door turns with it: Ben's page holds the
// turned wall and the door still hosted on it, and every body, the door's included, is the server's.
// She arrays it round a centre, three in all, and the copies each carry a door; one undo takes the
// whole array away and one redo puts it back. She copies the turned wall, with its door, by picking
// a base point and a target, and tries to turn the copy's door alone: refused in words. She mirrors
// the copy about the first wall (picking its line), then about an axis she draws without keeping the
// original; moves it by a typed distance and angle; and arrays it in a row. Ben sees every one, with
// the bodies the server's. Nobody changes what the other touched in the last 30 s without the other
// letting go first.
// Waits for what a page shows, for as long as the slowest runner needs: 30 s.
async function mdUntil(read, ok, label) {
  for (let tries = 0; tries < 300; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  const walls = await ben.evaluate(() => {
    const steps = (text) => Number(String(text).split(':').pop()) / 6400;
    return [...window.spare.elements.values()]
      .filter((p) => p.el.recipe.op === 'wall.layered' && p.fill?.recipe?.args?.start && p.el.placement.x + steps(p.fill.recipe.args.start[0]) > 11000)
      .map((p) => `${p.el.id}: ${[...p.fill.recipe.args.start, ...p.fill.recipe.args.end].map((v) => steps(v) + p.el.placement.x * 0).join(', ')}`);
  });
  console.log(`      walls at the right of the plan: ${walls.join(' | ')}`);
  const said = await anna.evaluate(() => ({ tool: S.tool, toast: document.getElementById('toast-m')?.textContent, problem: document.querySelector('#pv-side [data-problem]')?.textContent, pend: S.pend, side: document.querySelector('#pv-side')?.textContent.slice(0, 300) }));
  console.log(`      Anna's page: ${JSON.stringify(said)}`);
  throw new Error(`FAILED: ${label}`);
}
await cwHome(anna);
await cwHome(ben);
// The crop section left a model view open, which shows less of the ground: go back to the floor plan.
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await anna.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
await ben.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
const mdCanvas = await boxOf(anna.locator('#pv-canvas svg'), 'the plan');
const mdEdge = await onPlan(anna, 14000, 2000);
check(mdEdge.x < mdCanvas.x + mdCanvas.width - 20 && mdEdge.x > mdCanvas.x, "the ground the section draws on is on Anna's plan");
const mdKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const mdFrom = await onPlan(anna, 12600, 2000);
const mdTo = await onPlan(anna, 14400, 2000);
await anna.mouse.click(mdFrom.x, mdFrom.y);
await anna.mouse.click(mdTo.x, mdTo.y);
await anna.keyboard.press('Escape');

// A wall's line in the model, in millimetres, from the recipe the server filled for it.
const mdLine = (page, id) =>
  page.evaluate((i) => {
    const piece = window.spare.elements.get(i);
    const args = piece?.fill?.recipe?.args;
    if (!args?.start) return null;
    const steps = (text) => Number(String(text).split(':').pop()) / 6400;
    const [sx, sy] = args.start.map(steps);
    const [ex, ey] = args.end.map(steps);
    const { x, y } = piece.el.placement;
    return [sx + x, sy + y, ex + x, ey + y];
  }, id);
const mdSame = (got, want) => got !== null && want.every((value, i) => Math.abs(value - got[i]) < 0.5);
const mdShow = (list) => (list === null ? 'not filled' : list.map((n) => n.toFixed(1)).join(', '));
// Both browsers hold a wall at the line asked for, once the server has filled it.
const mdLineIs = async (id, want, what) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    await mdUntil(() => mdLine(page, id), (got) => mdSame(got, want), `${name}'s page holds ${what} at ${want.map((n) => n.toFixed(1)).join(', ')}`);
  }
};
// The id of the wall (not one known) that runs along `want` in this page, once there is one.
const mdWallAt = (page, known, want) =>
  mdUntil(
    () =>
      page.evaluate(
        ([known, want]) => {
          const steps = (text) => Number(String(text).split(':').pop()) / 6400;
          for (const piece of window.spare.elements.values()) {
            const args = piece.fill?.recipe?.args;
            if (piece.el.recipe.op !== 'wall.layered' || known.includes(piece.el.id) || !args?.start) continue;
            const { x, y } = piece.el.placement;
            const [sx, sy] = args.start.map(steps);
            const [ex, ey] = args.end.map(steps);
            const got = [sx + x, sy + y, ex + x, ey + y];
            if (want.every((value, i) => Math.abs(value - got[i]) < 0.5)) return piece.el.id;
          }
          return null;
        },
        [known, want],
      ),
    (id) => id !== null,
    `a wall along ${want.map((n) => n.toFixed(1)).join(', ')}`,
  );
// The wall Anna drew, found by where it runs, in Ben's page.
const [mdWall] = [await mdWallAt(ben, [], [12600, 2000, 14400, 2000])];
const mdDoorOn = (page, wall) =>
  mdUntil(
    () => page.evaluate((w) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === w)?.el.id ?? null, wall),
    (id) => id !== null,
    `a door on ${wall}`,
  );
// The body each page built for each is the server's.
const mdBodiesMatch = async (ids, label) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    for (const id of ids) {
      await mdUntil(
        async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await page.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
        ([server, here]) => Boolean(server) && server === here,
        `${name}'s page builds ${id} as the server does ${label}`,
      );
    }
  }
  pass(`${ids.length} bodies are the server's in both browsers ${label}`);
};
// Picks an element by a point along a wall (or the middle of anything else), and waits for it to be chosen.
const mdPick = async (page, id, along = 0.85) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  let at;
  if (along === null) {
    const found = await box(page, id);
    at = { x: found.x + found.width / 2, y: found.y + found.height / 2 };
  } else {
    const line = await mdLine(page, id);
    at = await onPlan(page, line[0] + (line[2] - line[0]) * along, line[1] + (line[3] - line[1]) * along);
  }
  await page.mouse.click(at.x, at.y);
  await page.waitForFunction((i) => S.sel === i, id);
};
// Starts a Modify tool from the ribbon, wherever its button is shown.
const mdTool = async (page, tool) => {
  const button = () => page.locator(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`).filter({ visible: true }).first();
  if (!(await button().count())) await page.locator('#ribbon [role="tab"]', { hasText: /^Modify$/ }).first().click();
  await button().click();
  await page.waitForSelector(`#pv-side [data-modify-tool="${tool}"]`);
};
const mdClick = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
};
const mdField = (key) => `#pv-side [data-key="modify-${key}"]`;
const mdTyped = async (page, key, text) => {
  await page.locator(mdField(key)).fill(text);
  await page.locator(mdField(key)).press('Enter');
};
const mdGone = (id) => !window.spare.elements.has(id);
const mdThere = (id) => window.spare.elements.has(id);

// The door: the door tool, a click a quarter of the way along the wall.
await mdLineIs(mdWall, [12600, 2000, 14400, 2000], 'the wall');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForFunction(() => S.tool === 'door');
await mdClick(anna, 13400, 2000);
let mdDoor;
try {
  mdDoor = await mdDoorOn(ben, mdWall);
} catch (error) {
  const said = await anna.evaluate(() => ({ tool: S.tool, toast: document.getElementById('toast-m')?.textContent, hint: document.getElementById('hint')?.textContent }));
  console.log(`      no door on the wall: ${JSON.stringify(said)}`);
  await shot(anna, 'anna-modify-no-door');
  throw error;
}
await anna.keyboard.press('Escape');
const mdDrawn = (id) => Boolean(document.querySelector(`g.element[data-id="${id}"] polygon.body`));
await anna.waitForFunction(mdDrawn, mdDoor);
await ben.waitForFunction(mdDrawn, mdDoor);
const mdAlong = (page, id) => page.evaluate((i) => window.spare.elements.get(i).el.props['@host.along'], id);
const mdAlongBefore = await mdAlong(ben, mdDoor);
await mdLineIs(mdWall, [12600, 2000, 14400, 2000], 'the wall');
await mdBodiesMatch([mdWall, mdDoor], 'where they were placed');

// Rotate: the centre is the wall's start, the angle is typed, 30 degrees counter-clockwise on the plan.
await mdPick(anna, mdWall);
await mdTool(anna, 'rotate');
await mdClick(anna, 12600, 2000);
await mdTyped(anna, 'rotation', '30');
const mdTurned = [12600, 2000, 12600 + 1800 * Math.cos(Math.PI / 6), 2000 - 1800 * Math.sin(Math.PI / 6)];
await mdLineIs(mdWall, mdTurned, 'the turned wall');
check((await mdAlong(ben, mdDoor)) === mdAlongBefore, "the door is still hosted on the turned wall at the same place along it, in Ben's browser");
check(await anna.evaluate(() => S.tool === 'select'), 'the tool ends once it has turned the wall');
await mdBodiesMatch([mdWall, mdDoor], 'after the 30 degree turn');
await shot(anna, 'anna-modify-turned');
pass("Anna turns a wall with a door by 30 degrees; the door goes with it, and its body is the server's in both browsers");

// Array round a centre: three in all, 120 degrees apart; each copy has a door; one undo, one redo.
await mdPick(anna, mdWall);
await mdTool(anna, 'array');
await anna.locator(mdField('mode')).selectOption('radial');
await anna.waitForSelector(mdField('step'));
await anna.locator(mdField('count')).fill('3');
await anna.locator(mdField('step')).fill('120');
const mdKnownTurn = [...mdKnown, mdWall, mdDoor];
const mdAbout = [13500, 2000];
const mdSpin = (degrees, [x, y]) => {
  const t = (-degrees * Math.PI) / 180;
  const [dx, dy] = [x - mdAbout[0], y - mdAbout[1]];
  return [mdAbout[0] + dx * Math.cos(t) - dy * Math.sin(t), mdAbout[1] + dx * Math.sin(t) + dy * Math.cos(t)];
};
const mdRing = [120, 240].map((degrees) => [...mdSpin(degrees, [mdTurned[0], mdTurned[1]]), ...mdSpin(degrees, [mdTurned[2], mdTurned[3]])]);
await mdClick(anna, mdAbout[0], mdAbout[1]);
const mdRingWalls = [];
for (const want of mdRing) mdRingWalls.push(await mdWallAt(ben, mdKnownTurn, want));
const mdRingDoors = [];
for (const wall of mdRingWalls) mdRingDoors.push(await mdDoorOn(ben, wall));
check(new Set([mdWall, ...mdRingWalls]).size === 3 && mdRingDoors.every((id) => id !== mdDoor), 'a radial array of three makes two walls, each with its own door, in Ben\'s browser');
for (const wall of mdRingWalls) await mdLineIs(wall, mdRing[mdRingWalls.indexOf(wall)], 'a wall of the ring');
await mdLineIs(mdWall, mdTurned, 'the first wall, which the array leaves where it was');
await mdBodiesMatch([...mdRingWalls, ...mdRingDoors], 'in the ring, doors included');
await shot(ben, 'ben-modify-ring');
await anna.click('#qat [data-act="stackundo"]');
for (const page of [anna, ben]) {
  for (const id of [...mdRingWalls, ...mdRingDoors]) await page.waitForFunction(mdGone, id);
}
pass('one undo takes the whole ring away, walls and doors, in both browsers');
await anna.click('#qat [data-act="stackredo"]');
for (const page of [anna, ben]) {
  for (const id of [...mdRingWalls, ...mdRingDoors]) await page.waitForFunction(mdThere, id);
}
await mdBodiesMatch([...mdRingWalls, ...mdRingDoors], 'after the redo');
await anna.click('#qat [data-act="stackundo"]');
for (const page of [anna, ben]) {
  for (const id of [...mdRingWalls, ...mdRingDoors]) await page.waitForFunction(mdGone, id);
}
pass('one redo puts the whole ring back, and a second undo takes it away again, in both browsers');

// Copy: a base point and a target, 3 m down the plan; the copy brings its own door.
await mdPick(anna, mdWall);
await mdTool(anna, 'copy');
await mdClick(anna, 12000, 2600);
await mdClick(anna, 12000, 5600);
const mdCopyLine = [mdTurned[0], mdTurned[1] + 3000, mdTurned[2], mdTurned[3] + 3000];
const mdCopy = await mdWallAt(ben, mdKnownTurn, mdCopyLine);
const mdCopyDoor = await mdDoorOn(ben, mdCopy);
check(mdCopy !== mdWall && mdCopyDoor !== mdDoor, 'Anna copies the wall with its door: Ben has both walls and both doors');
await mdLineIs(mdWall, mdTurned, 'the first wall, which the copy leaves where it was');
await mdLineIs(mdCopy, mdCopyLine, 'the copy');
check((await mdAlong(ben, mdCopyDoor)) === mdAlongBefore, "the copy's door is hosted on the copy at the same place along it");
await mdBodiesMatch([mdWall, mdDoor, mdCopy, mdCopyDoor], 'after the copy');
await shot(ben, 'ben-modify-copy');

// A hosted element turned alone is refused in words, and nothing changes.
await mdPick(anna, mdCopyDoor, null);
await mdTool(anna, 'rotate');
await mdClick(anna, 12000, 5600);
await mdTyped(anna, 'rotation', '20');
try {
  await anna.waitForSelector('#pv-side [data-problem="modify"]');
} catch (error) {
  const said = await anna.evaluate(() => ({ tool: S.tool, sel: S.sel, pend: S.pend, toast: document.getElementById('toast-m')?.textContent, side: document.querySelector('#pv-side')?.textContent.slice(0, 400) }));
  console.log(`      Anna's page after turning the door: ${JSON.stringify(said)}`);
  throw error;
}
const mdRefusal = await anna.locator('#pv-side [data-problem="modify"]').textContent();
check(mdRefusal.length > 10 && /host|wall/i.test(mdRefusal), `a door turned alone is refused in words: "${mdRefusal}"`);
check(await anna.evaluate(() => S.tool === 'rotate'), 'the tool stays, with the reason, after a refusal');
await anna.keyboard.press('Escape');
await mdLineIs(mdCopy, mdCopyLine, 'the copy, unchanged by the refusal');

// Mirror, picking a line: the copy about the first wall, keeping the original.
const mdReflect = ([x, y]) => {
  const [dx, dy] = [mdTurned[2] - mdTurned[0], mdTurned[3] - mdTurned[1]];
  const t = ((x - mdTurned[0]) * dx + (y - mdTurned[1]) * dy) / (dx * dx + dy * dy);
  return [2 * (mdTurned[0] + t * dx) - x, 2 * (mdTurned[1] + t * dy) - y];
};
const mdMirroredLine = [...mdReflect([mdCopyLine[0], mdCopyLine[1]]), ...mdReflect([mdCopyLine[2], mdCopyLine[3]])];
await mdPick(anna, mdCopy, 0.9);
await mdTool(anna, 'mirror');
await anna.waitForSelector(mdField('axis'));
await mdClick(anna, mdTurned[0] + (mdTurned[2] - mdTurned[0]) * 0.85, mdTurned[1] + (mdTurned[3] - mdTurned[1]) * 0.85);
const mdKnownCopy = [...mdKnownTurn, mdCopy, mdCopyDoor];
const mdMirror = await mdWallAt(ben, mdKnownCopy, mdMirroredLine);
const mdMirrorDoor = await mdDoorOn(ben, mdMirror);
await mdLineIs(mdCopy, mdCopyLine, 'the wall mirrored, which stays where it was');
await mdBodiesMatch([mdMirror, mdMirrorDoor], 'after the mirror, the door too');
pass('Anna mirrors a wall with its door about a wall she picks, keeping the original; Ben has the mirrored wall and door, bodies matching');

// Mirror again, drawing the axis and not keeping the original: the mirrored wall takes the original's place.
await mdPick(anna, mdMirror, 0.9);
await mdTool(anna, 'mirror');
await anna.locator(mdField('axis')).selectOption('draw');
await anna.locator(mdField('keep')).uncheck();
const mdCount = await ben.evaluate(() => window.spare.elements.size);
await mdClick(anna, 12100, 3000);
await mdClick(anna, 12100, 4000);
const mdFlip = ([x, y]) => [24200 - x, y];
const mdFlippedLine = [...mdFlip([mdMirroredLine[0], mdMirroredLine[1]]), ...mdFlip([mdMirroredLine[2], mdMirroredLine[3]])];
await mdLineIs(mdMirror, mdFlippedLine, 'the wall mirrored in place');
check((await ben.evaluate(() => window.spare.elements.size)) === mdCount, 'a mirror that does not keep the original makes nothing new');
await mdBodiesMatch([mdMirror, mdMirrorDoor], 'after the mirror in place');

// Move, by a typed distance and angle: 500 mm straight up the plan.
await mdPick(anna, mdMirror, 0.92);
await mdTool(anna, 'move');
await anna.locator(mdField('distance')).fill('500 mm');
await anna.locator(mdField('angle')).fill('90');
await anna.click('#pv-side [data-act="stackmodifyapply"]');
const mdMovedLine = [mdFlippedLine[0], mdFlippedLine[1] - 500, mdFlippedLine[2], mdFlippedLine[3] - 500];
await mdLineIs(mdMirror, mdMovedLine, 'the wall moved by a typed distance and angle');
await mdBodiesMatch([mdMirror, mdMirrorDoor], 'after the move');

// Array in a row, 600 mm apart, picked with two clicks: two more walls, each with its door.
await mdPick(anna, mdMirror, 0.92);
await mdTool(anna, 'array');
await anna.locator(mdField('mode')).selectOption('linear');
await anna.locator(mdField('count')).fill('3');
await mdClick(anna, 12000, 8800);
await mdClick(anna, 12000, 8200);
const mdRowLines = [1, 2].map((k) => [mdMovedLine[0], mdMovedLine[1] - 600 * k, mdMovedLine[2], mdMovedLine[3] - 600 * k]);
const mdKnownAll = [...mdKnownCopy, mdMirror, mdMirrorDoor];
const mdRowWalls = [];
for (const want of mdRowLines) mdRowWalls.push(await mdWallAt(ben, mdKnownAll, want));
const mdRowDoors = [];
for (const wall of mdRowWalls) mdRowDoors.push(await mdDoorOn(ben, wall));
check(new Set(mdRowWalls).size === 2, 'an array of three in a row makes two copies, each with its door, in Ben\'s browser');
await mdBodiesMatch([...mdRowWalls, ...mdRowDoors], 'in the row');
await anna.waitForTimeout(500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length > 0) console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the moved, copied, turned, mirrored and arrayed walls' and doors' included, matches the server's`);
}
await shot(ben, 'ben-modify-done');
console.log('\n   Sections and elevations, in the plan and opened');
// Covers: app/tools/views/ server/src/section.rs app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/ app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
//   app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs
// Anna draws a wall in clear ground and puts a door in it, then draws a section across the wall
// through the door with the section tool; Ben sees its mark in his plan, with its name and the side
// it looks to. She turns it round and back from its properties. A second press on a mark opens the
// view: on a server with the geometry kernel both pages draw what the server draws of it, the wall's
// layers cut and filled by material with the opening in them where the door is (the cut stops above
// the door's head), the same bytes in both; on the default build the server says in words that it
// cannot draw. A section along neither axis is made and marked, and the server says in words it is
// not drawn yet. Anna presses the elevation tool once and the four elevations of the building are
// made; one more is made by direction. Ben opens an elevation and both pages draw the same outline.
const svKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const svHome = async (page) => {
  await page.keyboard.press('Escape');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await svHome(anna);
await svHome(ben);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const svFrom = await onPlan(anna, 7500, 9200);
const svTo = await onPlan(anna, 12500, 9200);
await anna.mouse.click(svFrom.x, svFrom.y);
await anna.mouse.click(svTo.x, svTo.y);
const svWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(svWallOf, svKnown);
const svWall = await ben.evaluate(svWallOf, svKnown);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
const svWallBox = await box(anna, svWall);
await anna.mouse.click(svWallBox.x + svWallBox.width / 2, svWallBox.y + svWallBox.height / 2);
const svDoorOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.kind === 'door' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(svDoorOf, svKnown);
const svDoor = await ben.evaluate(svDoorOf, svKnown);
await anna.keyboard.press('Escape');
// Where the door stands along the wall, as the page draws it: the section goes through its middle.
const svDoorAt = await ben.evaluate((id) => {
  const piece = window.spare.elements.get(id);
  const { x } = window.spare.elements.get(id).el.placement;
  const { min, max } = piece.shape.bounds;
  return Math.round((x + (min[0] + max[0]) / 2) / 50) * 50;
}, svDoor);
check(svDoorAt > 7500 && svDoorAt < 12500, `Anna's door stands in her wall, its middle at ${svDoorAt} mm along the plan`);

// The section tool, from the View tab: two picks across the wall, through the door.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:section"]');
await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
const svA = await onPlan(anna, svDoorAt, 10200);
const svB = await onPlan(anna, svDoorAt, 8400);
await anna.mouse.click(svA.x, svA.y);
await anna.mouse.click(svB.x, svB.y);
await anna.keyboard.press('Escape');
const svMark = 'g.secmark[data-kind="section"]';
for (const page of [anna, ben]) await page.waitForSelector(svMark);
const svId = await ben.locator(svMark).first().getAttribute('data-section');
const svListed = async (id) =>
  (await asAnna('views')).find((v) => v.id === id);
const svRecord = await svListed(svId);
check(
  svRecord?.kind === 'section' && svRecord.line.look === 'left' && Number.parseFloat(svRecord.line.from.x) === svDoorAt && Number.parseFloat(svRecord.line.to.y) === 8400,
  "Anna's section is a view of the model with her line, looking to the left of it, and is in the server's list",
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mark = page.locator(`g.secmark[data-section="${svId}"]`);
  check(
    (await mark.getAttribute('data-name')) === svRecord.name && (await mark.getAttribute('data-look')) === 'left',
    `${name}'s plan draws the section's mark, named ${svRecord.name}, with its head and its tail`,
  );
  check((await mark.locator('[data-section-head]').count()) === 1 && (await mark.locator('[data-section-tail]').count()) === 1, `${name}'s mark has one head and one tail`);
}
await shot(anna, 'anna-section-mark');

// Anna presses the head once: its properties show; she turns the section round and back.
const svHead = (page, id) => boxOf(page.locator(`g.secmark[data-section="${id}"] [data-section-head]`), "the section's head");
const svAt = await svHead(anna, svId);
await anna.mouse.click(svAt.x + svAt.width / 2, svAt.y + svAt.height / 2);
await anna.waitForSelector(`#pv-side [data-section-palette="${svId}"]`);
await anna.click(`#pv-side [data-act="stacksecflip"]`);
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svId}"][data-look="right"]`);
pass("Anna turns the section round in its properties: both plans draw its arrow to the other side");
await anna.click(`#pv-side [data-act="stacksecflip"]`);
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svId}"][data-look="left"]`);
check((await svListed(svId)).line.look === 'left', 'and back, as the server lists it');
await anna.locator('#pv-side input[data-sec="depth"]').fill('6 m');
await anna.locator('#pv-side input[data-sec="depth"]').press('Enter');
await until(async () => (await svListed(svId)).line.depth, (depth) => depth === '6000 mm', 'the server holds the depth Anna typed');
pass('Anna sets the far clip in its properties; the server holds 6 m');

// Opening: a second press on the head. Each page opens it for itself.
const svOpen = async (page, id) => {
  const at = await svHead(page, id);
  await page.mouse.dblclick(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForFunction((view) => S.view === `sec-${view}`, id);
};
await svOpen(anna, svId);
await svOpen(ben, svId);
const svDrawn = '#pv-canvas g.drawn[data-section-view]';
const svNote = '[data-section-note]';
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${svDrawn} path[data-material]`);
  // The cut wall's own edge at the door's head: the opening's top, a line named for the door's
  // head at 2100 mm (the view's y runs up the sheet and is written negated).
  const headLines = (page) =>
    page.evaluate(
      ([sel, role]) =>
        [...document.querySelectorAll(`${sel} line`)]
          .filter((line) => line.getAttribute('data-role') === role)
          .map((line) => Number(line.getAttribute('y1'))),
      [svDrawn, `tool(${svDoor}).head`],
    );
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const heads = await headLines(page);
    check(
      heads.length > 0 && heads.every((y) => y === -2100),
      `${name}'s section fills the cut wall by material and has the opening in it: the wall's cut has an edge at the door's head, 2100 mm up (${JSON.stringify(heads)})`,
    );
  }
  const svBytes = await Promise.all([anna, ben].map((page) => page.locator(svDrawn).innerHTML()));
  check(svBytes[0] === svBytes[1] && svBytes[0].length > 200, 'both pages draw the same section, the one the server drew');
  await shot(anna, 'anna-section-open');
  await shot(ben, 'ben-section-open');
} else {
  for (const page of [anna, ben]) await page.waitForSelector(svNote);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForFunction((sel) => document.querySelector(sel)?.textContent.includes('without the geometry kernel'), svNote);
    pass(`${name}'s section view says in the server's words that it is not drawn on this build`);
  }
  pass("(the stand-in draws no sections: the kernel's run checks the cut wall and the opening in it)");
}
const svBack = async (page) => {
  await page.click('button.leaf[data-act="view"][data-a="l1"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
};
await svBack(anna);
await svBack(ben);

// A section along neither axis is made and marked; opening it, the server says it is not drawn yet.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:section"]');
await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
const svC = await onPlan(anna, svDoorAt - 1500, 10000);
const svD = await onPlan(anna, svDoorAt + 1500, 9600);
await anna.mouse.click(svC.x, svC.y);
await anna.mouse.click(svD.x, svD.y);
await anna.keyboard.press('Escape');
const svSlanted = `${svMark}[data-section]:not([data-section="${svId}"])`;
for (const page of [anna, ben]) await page.waitForSelector(svSlanted);
const svSlantId = await ben.locator(svSlanted).first().getAttribute('data-section');
check(
  (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-y0')) !== (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-y1')) &&
    (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-x0')) !== (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-x1')),
  "Anna's second section runs along neither axis, and is marked in both plans",
);
if (withKernel) {
  await svOpen(anna, svSlantId);
  await anna.waitForSelector(svNote);
  await anna.waitForFunction((sel) => document.querySelector(sel)?.textContent.includes('along a grid axis'), svNote);
  pass('opening it, the server says in words that only a line along a grid axis is drawn yet');
  await svBack(anna);
}
const svSlantAt = await svHead(anna, svSlantId);
await anna.mouse.click(svSlantAt.x + svSlantAt.width / 2, svSlantAt.y + svSlantAt.height / 2);
await anna.waitForSelector(`#pv-side [data-section-palette="${svSlantId}"]`);
await anna.click('#pv-side [data-act="stacksecdelete"]');
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svSlantId}"]`, { state: 'detached' });
pass('Anna deletes it from its properties and it is gone from both plans');

// The elevation tool: one press makes the building's four elevations.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:elevation"]');
await anna.waitForSelector('#pv-side select[data-key="elevation-new-faces"]');
const svPress = await onPlan(anna, -2000, 3000);
await anna.mouse.click(svPress.x, svPress.y);
const svElevations = 'g.secmark[data-kind="elevation"]';
for (const page of [anna, ben]) await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 4, svElevations);
const svViews = await asAnna('views');
const svNames = svViews.filter((v) => v.kind === 'elevation').map((v) => v.name).sort();
check(
  svNames.join() === 'East elevation,North elevation,South elevation,West elevation' && svViews.filter((v) => v.kind === 'elevation').every((v) => v.line.look === 'left'),
  "one press of Anna's makes the four elevations, each looking at its face, and Ben's plan marks all four",
);
// By direction: the same press with one face chosen.
await anna.locator('#pv-side select[data-key="elevation-new-faces"]').selectOption('east');
await anna.mouse.click(svPress.x, svPress.y);
for (const page of [anna, ben]) await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 5, svElevations);
check(
  (await asAnna('views')).some((v) => v.name === 'East elevation 2'),
  'and one by direction makes one more, named so that no name is taken twice',
);
await anna.keyboard.press('Escape');

// Ben opens the north elevation; Anna opens it too.
const svNorth = svViews.find((v) => v.name === 'North elevation').id;
// An elevation's head can lie off the plan's edge, round the whole building: the project browser's
// list of model views opens it as well.
const svFromList = async (page, id) => {
  await page.evaluate(() => {
    const group = document.querySelector('#browser details[data-k="Views"]');
    if (group) group.open = true;
  });
  await page.locator(`#browser button.leaf[data-act="stackview"][data-a="${id}"]`).click();
  await page.waitForFunction((view) => S.view === `sec-${view}`, id);
};
await svFromList(ben, svNorth);
await svFromList(anna, svNorth);
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${svDrawn} line[data-element]`, { state: 'attached' });
  const outlines = await Promise.all([anna, ben].map((page) => page.locator(svDrawn).innerHTML()));
  check(outlines[0] === outlines[1] && outlines[0].includes('data-role'), 'Ben and Anna draw the same north elevation, outlines of what the server sees');
  await shot(ben, 'ben-elevation-open');
} else {
  for (const page of [anna, ben]) await page.waitForSelector(svNote);
  pass('(the stand-in draws no elevations either)');
}
await svBack(anna);
await svBack(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check((await page.locator('#pv-canvas g.element').count()) > 0, `${name} is back in the plan, with the model's elements drawn again`);
}
console.log('\n   Railings, on a stair and along a path');
// Covers: app/tools/architecture/railing.js crates/construct-railings/
//   crates/construct-api/src/cloud/railings.rs crates/construct-regen/src/railings.rs
//   crates/construct-regen/src/railing_plan.rs app/tools/architecture/stair.js crates/construct-stairs/
//   crates/construct-api/src/cloud/stairs.rs crates/construct-regen/src/stairs.rs
//   crates/construct-regen/src/stair_plan.rs app/tools/project/levels.js crates/construct-levels/
//   crates/construct-api/src/cloud/levels.rs crates/construct-regen/src/levels.rs
//   app/tools/project/warnings.js crates/construct-warnings/ crates/construct-api/src/cloud/warnings.rs
// Ben makes a level 3.1 m above Level 1 and Anna makes a main private stair up to it. She picks the
// railing tool and picks the stair: a railing is made on it, and Ben sees its top rail, its posts and
// every baluster the server laid out, and its shape built for 3D. Ben moves the level up and the
// railing is laid out again with the stair, with more balusters, in both browsers. Anna sketches a
// railing of two segments by clicking its points and pressing Enter: a post at each end and the
// corner, balusters by the type's spacing. She changes the path from her palette, and the balusters
// are laid out again in both browsers; a point that leaves a segment no length is refused in the
// server's words; a top rail lower than the code's least is the server's warning, with its clause,
// in her palette and in the model's list, and her undo takes it away. A fresh load draws the same,
// and she deletes the railings and the stair, and Ben the level.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await stairLevelDialog();
await makeLevel('Rail top', `${stairBase + 3100} mm`);
await levelSection('Rail top').waitFor();
await stairLevelClose();
const rlTop = (await stairLevels()).find((l) => l.name === 'Rail top');
check(rlTop.shown === `${stairBase + 3100} mm`, 'Ben makes a level 3100 mm above Level 1');

// Anna's stair, as in the stairs section: two clicks, its top the new level.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:stair"]');
const rlStairField = (key) => `#pv-side [data-key="stair-${key}"]`;
await anna.waitForSelector(`${rlStairField('top')} option[value="${rlTop.id}"]`, { state: 'attached' });
await anna.locator(rlStairField('top')).selectOption(rlTop.id);
await anna.locator(rlStairField('category')).selectOption('main-private');
await anna.waitForFunction((id) => document.querySelector('#pv-side [data-key="stair-top"]')?.value === id, rlTop.id);
const rlKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
for (const [x, y] of [[13300, 6000], [13300, 5000]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
const rlStairOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'stair' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(rlStairOf, rlKnown);
const rlStair = await ben.evaluate(rlStairOf, rlKnown);
await anna.keyboard.press('Escape');
// The middle of a stair's first run, as the server filled it (grid steps, 6400 to the millimetre).
const rlStairMiddle = (id) => {
  const quad = window.spare.elements.get(id)?.fill?.recipe?.args?.pieces?.[0]?.plan;
  return quad && [0, 1].map((axis) => quad.reduce((sum, corner) => sum + corner[axis], 0) / quad.length / 6400);
};
await anna.waitForFunction(rlStairMiddle, rlStair);

// The railing tool: the stair is picked, and a railing is made on it.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:railing"]');
await anna.waitForSelector('#pv-side [data-railing-rules]');
const rlRules = await asAnna('railings');
check(
  (await anna.locator('#pv-side select[data-key="railing-category"] option').count()) === rlRules.categories.length + 1 &&
    (await anna.locator('#pv-side [data-railing-rules]').textContent()).includes('F4/AS1'),
  "the railing tool offers the rule set's categories as the server lists them, and names the code",
);
const rlMiddle = await anna.evaluate(rlStairMiddle, rlStair);
const rlKnownNow = await anna.evaluate(() => [...window.spare.elements.keys()]);
const rlStairAt = await onPlan(anna, rlMiddle[0], rlMiddle[1]);
await anna.mouse.click(rlStairAt.x, rlStairAt.y);
const rlRailingOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'railing' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(rlRailingOf, rlKnownNow);
const rlOnStair = await ben.evaluate(rlRailingOf, rlKnownNow);
await anna.keyboard.press('Escape');
const rlViews = async () => (await asAnna('railings')).railings;
const rlView = async (id) => (await rlViews()).find((r) => r.id === id);
const rlParts = ([id, part, count]) => document.querySelectorAll(`g.element[data-id="${id}"] [data-railing-piece^="${part}."]`).length === count;
const rlLaid = await until(() => rlView(rlOnStair), (r) => r?.laid?.balusters > 0, 'the server lays the railing on the stair out');
check(
  rlLaid.stair === rlStair && rlLaid.refusal === null && rlLaid.side === 'both' && rlLaid.laid.posts >= 4,
  'the server holds a railing on the stair, on both sides, laid out from the stair: balusters and posts counted',
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(rlParts, [rlOnStair, 'baluster', rlLaid.laid.balusters]);
  await page.waitForFunction(rlParts, [rlOnStair, 'post', rlLaid.laid.posts]);
  check(
    (await page.locator(`g.element[data-id="${rlOnStair}"] [data-railing-piece^="rail."]`).count()) > 0,
    `${name}'s plan draws the railing's top rail, its ${rlLaid.laid.posts} posts and its ${rlLaid.laid.balusters} balusters, as the server laid them out`,
  );
}
const rlTall = await ben.evaluate((id) => {
  const shape = window.spare.elements.get(id)?.shape;
  return shape ? shape.bounds.max[2] - shape.bounds.min[2] : 0;
}, rlOnStair);
check(rlTall > 3000, `Ben's page builds the railing's shape for 3D, as tall as the flight it follows (${rlTall} mm)`);
await shot(ben, 'ben-railing-on-stair');

// Ben moves the stair's top level up: the stair is laid out again and the railing with it.
const rlMoveTop = async (typed) => {
  const want = `${Math.round(Number.parseFloat(typed) * 1000)} mm`;
  const topAt = async () => (await stairLevels()).find((l) => l.id === rlTop.id);
  const key = `${manager} [data-key="level-elevation:${rlTop.id}"]`;
  await stairLevelDialog();
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const now = (await topAt()).shown;
    await ben.waitForFunction(([selector, shown]) => document.querySelector(selector)?.value === shown, [key, now]);
    await ben.locator(key).fill(typed);
    await ben.locator(key).press('Enter');
    for (let tries = 0; tries < 30; tries += 1) {
      if ((await topAt()).shown === want) {
        await stairLevelClose();
        return;
      }
      await ben.waitForTimeout(100);
    }
  }
  throw new Error(`FAILED: the railing's stair's top level moves to ${typed}`);
};
await rlMoveTop(`${(stairBase + 3500) / 1000} m`);
const rlLonger = await until(() => rlView(rlOnStair), (r) => r?.laid?.balusters > rlLaid.laid.balusters, "the server lays the railing out again with its stair's new height");
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(rlParts, [rlOnStair, 'baluster', rlLonger.laid.balusters]);
  pass(`${name}'s plan draws the railing laid out again with its stair: ${rlLonger.laid.balusters} balusters`);
}

// Anna sketches a railing: three points and Enter.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:railing"]');
await anna.waitForSelector('#pv-side [data-railing-sketch="empty"]');
const rlSketchKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const rlPoints = [[10000, 6000], [11500, 6000], [11500, 7200]];
for (const [x, y] of rlPoints) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
await anna.waitForSelector('#pv-side [data-railing-sketch="ready"]');
await anna.keyboard.press('Enter');
await ben.waitForFunction(rlRailingOf, rlSketchKnown);
const rlSketched = await ben.evaluate(rlRailingOf, rlSketchKnown);
await anna.keyboard.press('Escape');
const rlFirst = await until(() => rlView(rlSketched), (r) => r?.laid?.balusters > 0, 'the server lays the sketched railing out');
check(rlFirst.stair === null && rlFirst.laid.posts === 3, 'the server lays out the path of two segments: a post at each end and the corner');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(rlParts, [rlSketched, 'baluster', rlFirst.laid.balusters]);
  await page.waitForFunction(rlParts, [rlSketched, 'post', 3]);
  pass(`${name}'s plan draws its 3 posts and ${rlFirst.laid.balusters} balusters`);
}
const rlPoint = async (id) =>
  ben.evaluate((element) => window.spare.elements.get(element).el.recipe.args.path.points.map(([x, y]) => [x, y].map((v) => Number(v.split(':').pop()) / 6400)), id);
check(JSON.stringify(await rlPoint(rlSketched)) === JSON.stringify(rlPoints), "the railing in Ben's browser follows the points Anna clicked");

// She picks it by its rail and edits the path from the palette: the last point goes up to 8200.
const rlRailMiddle = (id) => {
  const piece = window.spare.elements.get(id)?.fill?.recipe?.args?.pieces?.find((p) => p.part === 'top-rail');
  if (!piece) return null;
  const mid = (axis) => piece.extrude.reduce((sum, c) => sum + c[axis], 0) / piece.extrude.length / 6400 + piece.by[axis] / 2 / 6400;
  return [mid(0), mid(1)];
};
const rlPick = async (page, id) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const middle = await page.evaluate(rlRailMiddle, id);
  const at = await onPlan(page, middle[0], middle[1]);
  await page.mouse.click(at.x, at.y);
  await page.waitForSelector('#pv-side [data-railing-element]');
};
await rlPick(anna, rlSketched);
await anna.waitForSelector('#pv-side [data-key="railing-point-2-y"]');
const rlLast = anna.locator('#pv-side [data-key="railing-point-2-y"]');
await rlLast.fill('8200 mm');
await rlLast.press('Enter');
const rlEdited = await until(() => rlView(rlSketched), (r) => r?.laid?.balusters > rlFirst.laid.balusters, 'the longer path takes more balusters');
check(rlEdited.laid.posts === 3, 'the path edited, the server lays it out again: more balusters on the longer segment, still 3 posts');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(rlParts, [rlSketched, 'baluster', rlEdited.laid.balusters]);
  pass(`${name}'s plan draws the balusters laid out again for the new path`);
}
check(JSON.stringify((await rlPoint(rlSketched)).at(-1)) === JSON.stringify([11500, 8200]), "the new point is in Ben's browser");

// A point that leaves a segment no length is refused in the server's words, beside the path.
await rlLast.fill('6000 mm');
await rlLast.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="railing-edit"]');
check(
  (await anna.locator('#pv-side [data-problem="railing-edit"]').textContent()).length > 10 && JSON.stringify((await rlPoint(rlSketched)).at(-1)) === JSON.stringify([11500, 8200]),
  "a point that leaves a segment no length is turned back in the server's words, and the path keeps its point",
);

// A top rail lower than the code's least is a warning with its clause, never a refusal.
const rlHeight = anna.locator('#pv-side [data-key="railing-own-height"]');
await rlHeight.fill('800 mm');
await rlHeight.press('Enter');
await anna.waitForSelector('#pv-side [data-railing-warning="railing.low"]');
check(
  /F4\/AS1/.test(await anna.locator('#pv-side [data-railing-warning="railing.low"]').textContent()) &&
    (await asAnna('warnings')).warnings.some((w) => w.identity === `railing.low|${rlSketched}`),
  "a top rail of 800 mm is the server's warning in Anna's palette, with the clause, and in the model's list",
);
await anna.click('#qat [data-act="stackundo"]');
await until(async () => (await asAnna('warnings')).warnings.some((w) => w.identity === `railing.low|${rlSketched}`), (still) => !still, 'her undo takes the warning away');
await anna.waitForFunction(() => !document.querySelector('#pv-side [data-railing-warning="railing.low"]'));
pass('her undo puts the top rail back and the warning goes, from her palette and the list');
await shot(anna, 'anna-railings');

// A fresh load draws the same railings, and every body built matches the server's.
await ben.reload();
await ben.waitForSelector('html[data-stack="ready"]');
await roofHome(ben);
await ben.waitForFunction(rlParts, [rlOnStair, 'baluster', rlLonger.laid.balusters]);
await ben.waitForFunction(rlParts, [rlSketched, 'baluster', rlEdited.laid.balusters]);
pass("a fresh load of Ben's page draws both railings as the open pages do");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the railings' included, matches the server's`);
}

// Anna deletes both railings and the stair; Ben removes the level.
await rlPick(anna, rlSketched);
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), rlSketched);
await rlPick(anna, rlOnStair);
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), rlOnStair);
check((await rlViews()).length === 0, 'Anna deletes both railings and they are gone from both plans and the server');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const rlStairAgain = await anna.evaluate(rlStairMiddle, rlStair);
const rlStairPick = await onPlan(anna, rlStairAgain[0], rlStairAgain[1]);
await anna.mouse.click(rlStairPick.x, rlStairPick.y);
await anna.waitForSelector('#pv-side [data-stair-element]');
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), rlStair);
await stairLevelDialog();
await ben.locator(`${manager} [data-key="level-delete:${rlTop.id}"]`).click();
await until(
  async () => (await stairLevels()).some((l) => l.id === rlTop.id),
  (still) => !still,
  "the railings' stair's top level is deleted",
);
await stairLevelClose();
pass("Anna deletes the stair and Ben the level, and the plan is as it was before the railings");
console.log('\n   Columns, at grid intersections');
// Covers: app/tools/architecture/column.js crates/construct-columns/
//   crates/construct-api/src/cloud/columns.rs crates/construct-regen/src/columns.rs
//   crates/construct-regen/src/column_plan.rs app/tools/architecture/grid.js crates/construct-grids/
//   crates/construct-api/src/cloud/grids.rs crates/construct-regen/src/datum.rs
//   app/tools/project/schedules.js crates/construct-schedules/ crates/construct-api/src/cloud/schedules.rs
//   app/tools/project/warnings.js crates/construct-warnings/ crates/construct-api/src/cloud/warnings.rs
// Anna draws two vertical and two horizontal grid lines in clear ground with the grid tool, picks the
// column tool, has the server make its default column types, chooses the 400 by 400 type with an
// unconnected height of 3 m and the way "pick grid lines", and clicks the four lines: the tool shows a
// dot at each crossing and says how many. One button places a column at each crossing, and Ben sees
// the four, each drawn cut (filled) because it stands across the plan's cut plane, each on its two
// grid lines on the server, each the section of its type. Ben makes a schedule of columns from the
// project browser and its table has the four rows. Anna places a column turned 30 degrees at a point,
// and a short one that ends below the cut plane, drawn as a thin outline. Anna deletes a grid line two
// of the columns stand on: both stay where they were as points, the warnings list says so, Ben's
// properties palette says so, and Anna's undo puts the grid line and their place on it back. Nobody
// changes what the other touched in the last 30 s without the other letting go first.
// This section's own helpers: a started run (one section on a saved state) has none of an earlier section's.
const colToArchitecture = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
const colOnPlan = (page, x, y) =>
  page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const at = svg.createSVGPoint();
    at.x = mx;
    at.y = my;
    const screen = at.matrixTransform(svg.getScreenCTM());
    return { x: screen.x, y: screen.y };
  }, [x, y]);
const colClick = async (page, x, y) => {
  const at = await colOnPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
};
const colOwnGrids = '#pv-canvas g.datum.own[data-kind="grid"]';
const colGridGroup = (id) => `#pv-canvas g.datum[data-datum="${id}"]`;
const colScheduleLeaf = (name) => `#browser [data-act="stackschedule"]:has(span:text-is("${name}"))`;
const colTable = '#stack-sched table[data-schedule-table]';
await colToArchitecture(anna);
await colToArchitecture(ben);
const colGridsBefore = await anna.locator(colOwnGrids).count();
const colDrawGrid = async (from, to) => {
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:grid"]');
  await colClick(anna, ...from);
  await colClick(anna, ...to);
  await anna.keyboard.press('Escape');
};
const colLines = [
  [[12700, 2500], [12700, 7500]],
  [[13700, 2500], [13700, 7500]],
  [[12400, 3500], [14000, 3500]],
  [[12400, 6000], [14000, 6000]],
];
for (const [at, [from, to]] of colLines.entries()) {
  await colDrawGrid(from, to);
  for (const page of [anna, ben]) await page.waitForFunction(([count, here]) => document.querySelectorAll(here).length === count, [colGridsBefore + at + 1, colOwnGrids]);
}
const colGridId = (page, [from]) => page.locator(`${colOwnGrids}[data-x0="${from[0]}"][data-y0="${from[1]}"]`).getAttribute('data-datum');
const colGrids = [];
for (const line of colLines) colGrids.push(await colGridId(anna, line));
pass("Anna draws two vertical and two horizontal grid lines with the grid tool, and Ben's browser draws them");

await anna.click('#ribbon [data-act="dtool"][data-a="architecture:column"]');
const colField = (key) => `#pv-side [data-key="column-${key}"]`;
await anna.waitForSelector(colField('defaults'));
check((await asAnna('columns')).types.length === 0, 'the model has no column types yet, and the tool offers to add the default ones');
await anna.click(colField('defaults'));
await anna.waitForSelector(`${colField('type')} option[value="column-concrete-400x400"]`, { state: 'attached' });
check(
  (await asAnna('columns')).types.length === 3 && (await anna.locator(`${colField('type')} option`).count()) === 3,
  'the column tool has the server make its default column types through the log, and offers them',
);
await anna.locator(colField('type')).selectOption('column-concrete-400x400');
await anna.locator(colField('top')).selectOption('free');
await anna.locator(colField('height')).fill('3000 mm');
await anna.locator(colField('height')).press('Enter');
// The value is the default, so no change is sent and the page does not let go of the field: click away, as a person does.
await anna.locator(colField('height')).blur();
await anna.locator(colField('mode')).selectOption('pick');
await anna.waitForSelector('#pv-side [data-column-picked]');
const colPick = async ([from, to], along) => {
  // A point on the line clear of its crossings.
  const at = from[0] === to[0] ? [from[0], along] : [along, from[1]];
  await colClick(anna, ...at);
};
const colPicks = [[colLines[0], 7000, [1, 0]], [colLines[2], 13200, [2, 1]], [colLines[1], 7000, [3, 2]], [colLines[3], 13200, [4, 4]]];
for (const [line, along, want] of colPicks) {
  await colPick(line, along);
  await anna.waitForFunction(
    ([count, crossings]) => new RegExp(`^${count} grid lines? picked, ${crossings} crossings?`).test(document.querySelector('#pv-side [data-column-picked]')?.textContent ?? ''),
    want,
  );
}
// The plan draws on the next frame, after the palette's words.
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas circle.column-cross').length === 4);
check(
  (await anna.locator('#pv-canvas circle.column-cross').count()) === 4,
  'four grid lines picked: the tool draws a dot at each of their four crossings, as the server lists them',
);
const colKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.click(colField('place'));
const colsOf = (known) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'column' && !known.includes(p.el.id)).map((p) => p.el.id).sort();
await ben.waitForFunction((known) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'column' && !known.includes(p.el.id)).length === 4, colKnown);
const colIds = await ben.evaluate(colsOf, colKnown);
await anna.keyboard.press('Escape');
const colView = async () => (await asAnna('columns')).columns.filter((c) => colIds.includes(c.id));
await until(colView, (cols) => cols.length === 4 && cols.every((c) => c.state === 'built'), 'the server builds the four columns');
const colRows = await colView();
const crossingsWanted = ['12700,3500', '12700,6000', '13700,3500', '13700,6000'];
const colCentre = (page, id) =>
  page.evaluate((one) => {
    const { min, max } = window.spare.elements.get(one).shape.bounds;
    return `${(min[0] + max[0]) / 2},${(min[1] + max[1]) / 2}`;
  }, id);
const colCentres = async (page) => (await Promise.all(colIds.map((id) => colCentre(page, id)))).sort();
check(
  colRows.every((c) => c.at.on === 'grids' && c.type === 'column-concrete-400x400' && c.height === '3000 mm' && c.top === null && c.base.level === '1') &&
    JSON.stringify([...new Set(colRows.flatMap((c) => [c.at.first, c.at.second]))].sort()) === JSON.stringify([...colGrids].sort()),
  'the server holds the four columns by their grid lines, of the 400 by 400 type, 3000 mm high, on the plan\'s level',
);
for (const page of [anna, ben]) {
  await page.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), colIds);
  check(JSON.stringify(await colCentres(page)) === JSON.stringify([...crossingsWanted].sort()), 'a column stands at each of the four crossings');
  const sizes = await page.evaluate((ids) => ids.map((id) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return [max[0] - min[0], max[1] - min[1], max[2] - min[2]].join('x');
  }), colIds);
  check(sizes.every((s) => s.startsWith('400x400x3000')), 'each is 400 by 400 and 3000 mm high');
  for (const id of colIds) await page.waitForSelector(`g.element[data-id="${id}"] .body.column.column-cut`);
}
pass('both browsers draw each column cut, filled, as it stands across the plan\'s cut plane');
await shot(ben, 'ben-columns');

// Ben makes a schedule of columns from the browser's Schedules group.
const colCloseSchedule = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
const colSchedIds = async (page, ids, label) => {
  const read = () => page.locator(`${colTable} tr[data-row]`).evaluateAll((rows) => rows.map((r) => r.dataset.row).sort()).catch(() => []);
  for (let tries = 0; tries < 100; tries += 1) {
    if (JSON.stringify(await read()) === JSON.stringify([...ids].sort())) return;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}: the rows were ${JSON.stringify(await read())}, wanted ${JSON.stringify(ids)}`);
};
await colToArchitecture(ben);
await ben.click('#browser [data-act="view"][data-a="l1"]');
await ben.locator('#browser [data-key="new-schedule-name"]').fill('Column list');
await ben.locator('#browser [data-key="new-schedule-category"]').selectOption({ label: 'Columns' });
await ben.locator('#browser [data-act="stacknewschedule"]').click();
await anna.waitForSelector(colScheduleLeaf('Column list'));
await ben.waitForSelector(colTable);
await colSchedIds(ben, colIds, "Ben's table of columns has a row for each of the four columns");
pass("Ben's schedule of columns lists the four columns Anna placed, and Anna's list shows the schedule");
await colCloseSchedule(ben);
const colSchedule = (await asAnna('schedules')).find((s) => s.name === 'Column list');
await ben.locator(`#browser [data-act="stackscheddelete"][data-a="${colSchedule.id}"]`).click();
await anna.waitForFunction((name) => ![...document.querySelectorAll('#browser [data-act="stackschedule"] span')].some((s) => s.textContent === name), 'Column list');

// A column turned 30 degrees at a point, and one that ends below the cut plane.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:column"]');
await anna.locator(colField('mode')).selectOption('point');
await anna.locator(colField('turn')).fill('30');
await anna.locator(colField('turn')).press('Enter');
const colKnownAgain = await anna.evaluate(() => [...window.spare.elements.keys()]);
await colClick(anna, 13200, 4750);
await ben.waitForFunction((known) => [...window.spare.elements.values()].some((p) => p.el.kind === 'column' && !known.includes(p.el.id)), colKnownAgain);
const colTurned = (await ben.evaluate(colsOf, colKnownAgain))[0];
const colTurnedRow = async () => (await asAnna('columns')).columns.find((c) => c.id === colTurned);
await until(colTurnedRow, (c) => c?.state === 'built', 'the server builds the turned column');
check((await colTurnedRow()).turn === '30' && (await colTurnedRow()).at.on === 'point', 'a column Anna clicks at a point is turned 30 degrees, on the server');
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => window.spare.elements.get(id)?.shape, colTurned);
  const across = await page.evaluate((id) => {
    const { min, max } = window.spare.elements.get(id).shape.bounds;
    return [max[0] - min[0], max[1] - min[1]];
  }, colTurned);
  check(across.every((a) => a >= 546 && a <= 548), `a 400 mm square turned 30 degrees is about 546 mm across: ${across}`);
}
await anna.locator(colField('turn')).fill('0');
await anna.locator(colField('turn')).press('Enter');
await anna.locator(colField('height')).fill('500 mm');
await anna.locator(colField('height')).press('Enter');
const colKnownLow = await anna.evaluate(() => [...window.spare.elements.keys()]);
await colClick(anna, 13200, 7200);
await ben.waitForFunction((known) => [...window.spare.elements.values()].some((p) => p.el.kind === 'column' && !known.includes(p.el.id)), colKnownLow);
const colLow = (await ben.evaluate(colsOf, colKnownLow))[0];
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${colLow}"] .body.column.column-below`);
pass("a column 500 mm high, which ends below the plan's cut plane, is drawn as a thin outline in both browsers");
await anna.keyboard.press('Escape');

// Anna deletes the grid line two of the columns stand on.
const colWarnings = async () => (await asAnna('warnings')).warnings.filter((w) => w.kind === 'column.grid_released');
check((await colWarnings()).length === 0, 'no column has lost a grid line yet');
const colV2 = colGrids[1];
const colV2Bubble = await boxOf(anna.locator(`${colGridGroup(colV2)} circle.bub`), 'the bubble of the second vertical grid line');
await anna.mouse.click(colV2Bubble.x + colV2Bubble.width / 2, colV2Bubble.y + colV2Bubble.height / 2);
await anna.waitForSelector(`${colGridGroup(colV2)}[data-picked="yes"]`);
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
await anna.waitForFunction((at) => !document.querySelector(at), colGridGroup(colV2));
await ben.waitForFunction((at) => !document.querySelector(at), colGridGroup(colV2));
const onV2 = colRows.filter((c) => c.at.first === colV2 || c.at.second === colV2).map((c) => c.id).sort();
check(onV2.length === 2, 'two of the four columns stand on that grid line');
await until(colWarnings, (found) => found.length === 2, 'the warnings list says two columns lost their grid line');
check(
  JSON.stringify((await colWarnings()).flatMap((w) => w.elements).sort()) === JSON.stringify(onV2) && (await colWarnings()).every((w) => w.severity === 'notice' && /which is deleted: it keeps its place as a point$/.test(w.words)),
  'the warnings list a notice for each, in words, and the other two columns are not in it',
);
const colAfter = await colView();
check(
  colAfter.every((c) => c.state === 'built') &&
    onV2.every((id) => colAfter.find((c) => c.id === id).at.on === 'point') &&
    colAfter.filter((c) => !onV2.includes(c.id)).every((c) => c.at.on === 'grids'),
  'every column still builds: the two keep their place as points and the others stay on their grid lines',
);
for (const page of [anna, ben]) {
  await page.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), colIds);
  check(JSON.stringify(await colCentres(page)) === JSON.stringify([...crossingsWanted].sort()), 'all four stand where they stood, in both browsers');
}
await ben.keyboard.press('Escape');
const colLostBox = await box(ben, onV2[0]);
await ben.mouse.click(colLostBox.x + colLostBox.width / 2, colLostBox.y + colLostBox.height / 2);
await ben.waitForSelector('#pv-side [data-column-released]');
check(
  /which was deleted\. It keeps its place as a point\.$/.test(await ben.locator('#pv-side [data-column-released]').textContent()),
  "Ben's properties palette tells him the column keeps its place as a point since its grid line was deleted",
);
check(
  (await ben.locator('#pv-side [data-column-element]').textContent()).includes('Concrete 400 x 400') &&
    (await ben.locator('#pv-side').textContent()).includes('0.48 m'),
  "the palette shows the column's type and its quantities (volume)",
);
await ben.keyboard.press('Escape');

// Anna's undo gives the grid line back, and the columns their place on it.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'grid.delete');
await anna.click('#qat [data-act="stackundo"]');
await ben.waitForSelector(colGridGroup(colV2));
await until(colView, (cols) => cols.every((c) => c.at.on === 'grids' && c.released === null), 'the undo puts the columns back on their grid lines');
await until(colWarnings, (found) => found.length === 0, 'and the notices go');
for (const page of [anna, ben]) {
  await page.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.shape), colIds);
  check(JSON.stringify(await colCentres(page)) === JSON.stringify([...crossingsWanted].sort()), 'the columns stand where they stood, in both browsers, on their grid lines again');
}
pass("Anna's undo of the grid line's deletion gives it back, and the columns' place on it");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the columns' included, matches the server's`);
}
console.log('\n   Ceilings, placed by a click in a room');
// Covers: app/tools/architecture/ceiling.js crates/construct-slabs/
//   crates/construct-api/src/cloud/ceilings.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs crates/construct-params/ crates/construct-api/src/cloud/params.rs
//   crates/construct-regen/src/parameters.rs
// Anna places a ceiling by a click inside the seed building's west half, in the Ceiling tool with a
// 600 by 1200 grid; Ben sees it drawn with its grid lines and the server's tile count, and the room
// under it takes its height from the ceiling (its volume falls). Anna sets the grid's angle and the
// ceiling's height in the palette, Ben sees both; a click where no walls close is refused in the
// server's words; Anna's delete and undo take it away and bring it back in both browsers; a fresh
// load agrees. Anna touches only the ceiling and Ben only looks.
const ceilingKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const ceilingRoom = await anna.evaluate(() => [...window.spare.elements.values()].find((p) => p.el.kind === 'room')?.el.id);
const ceilingRoomVolume = async () => {
  const view = await asAnna(`parameters/${ceilingRoom}`);
  return view.parameters.find((p) => p.id === 'room.volume')?.shown;
};
const volumeNumber = (text) => Number.parseFloat(text);
const ceilingRoomBefore = await ceilingRoomVolume();
await toArchitecture(anna);
await toArchitecture(ben);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:ceiling"]');
await anna.waitForSelector('#pv-side select[data-key="ceiling-type"]');
const ceilingTypeList = await asAnna('ceiling-types');
check(
  ['ceiling-plaster-13', 'ceiling-plaster-13-timber-45', 'ceiling-suspended-tile-15'].every((id) => ceilingTypeList.types.some((t) => t.id === id)),
  "the Ceiling tool lists the model's ceiling types, the defaults made through the log",
);
await anna.locator('#pv-side input[data-key="ceiling-offset"]').fill('2000 mm');
await anna.locator('#pv-side input[data-key="ceiling-offset"]').press('Enter');
await anna.locator('#pv-side select[data-key="ceiling-grid-on"]').selectOption('yes');
await anna.waitForSelector('#pv-side input[data-key="ceiling-tool-width"]');

// A click where no walls close: refused in the server's words, nothing made.
const ceilingCanvas = await boxOf(anna.locator('#pv-canvas svg'), 'the drawing');
await anna.mouse.click(ceilingCanvas.x + 30, ceilingCanvas.y + 30); // the plan's far corner, where no walls close
await anna.waitForFunction(() => /No closed loop of walls/.test(document.querySelector('#pv-side')?.textContent ?? ''));
check(
  (await anna.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'ceiling').length)) === 0,
  'a click where no walls close is refused in the server’s words, and no ceiling is made',
);

// A click inside the room.
const ceilingClick = await onPlan(anna, 3000, 4000);
await anna.mouse.click(ceilingClick.x, ceilingClick.y);
const ceilingOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.kind === 'ceiling' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(ceilingOf, ceilingKnown);
const ceilingId = await ben.evaluate(ceilingOf, ceilingKnown);
const ceilingRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, ceilingId);
check(
  ceilingRecord.recipe.op === 'ceiling' &&
    ceilingRecord.recipe.args.grid.width === 600 * 6400 &&
    ceilingRecord.recipe.args.grid.depth === 1200 * 6400 &&
    ceilingRecord.recipe.args.grid.angle === 0 &&
    ceilingRecord.props['@level.offset'] === `length:q0:${2000 * 6400}`,
  "the ceiling Anna places is in Ben's browser: its outline found in the room, 2000 mm over its level, a 600 by 1200 grid at 0 degrees",
);
for (const page of [anna, ben]) {
  await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
  await page.waitForSelector(`#pv-canvas path[data-ceiling-grid-lines="${ceilingId}"]`);
}
pass("both browsers draw the ceiling over its room, with its grid lines");
const ceilingTiles = async (want) => {
  const view = await until(
    () => asAnna(`parameters/${ceilingId}`),
    (read) => read.parameters?.some((p) => p.id === 'ceiling.tiles') && (want === undefined || read.parameters.find((p) => p.id === 'ceiling.tiles').shown === want),
    'the server counts the ceiling’s tiles',
  );
  return view.parameters.find((p) => p.id === 'ceiling.tiles').shown;
};
const tilesFirst = await ceilingTiles();
check(/^[0-9]+$/.test(tilesFirst) && Number(tilesFirst) > 0, `the server counts the grid's tiles over the ceiling, ${tilesFirst}`);
const ceilingRoomAfter = await until(ceilingRoomVolume, (v) => v && volumeNumber(v) < volumeNumber(ceilingRoomBefore), 'the room under the ceiling takes its height from it');
pass(`the room under it is bounded by the ceiling: its volume falls from ${ceilingRoomBefore} to ${ceilingRoomAfter}`);
await shot(ben, 'ben-ceiling');

// Anna picks it and changes its grid angle and its height in the palette.
await anna.keyboard.press('Escape');
// Its edge is what picks it (its fill takes no click, so the room under it stays pickable): a click
// just inside the outline's top edge, 2 px under it on the screen.
const ceilingEdge = await onPlan(anna, 3400, 225);
await anna.mouse.click(ceilingEdge.x, ceilingEdge.y + 2);
await anna.waitForSelector('#pv-side [data-ceiling-element]');
await anna.waitForFunction(
  (want) => document.querySelector('#pv-side [data-read-only="ceiling.tiles"]')?.textContent === want,
  tilesFirst,
);
pass("Anna's palette shows the ceiling's tiles read-only, the same as the server's");
const ceilingAngle = '#pv-side input[data-key="ceiling-grid-angle"]';
await anna.locator(ceilingAngle).fill('90');
await anna.locator(ceilingAngle).press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.grid?.angle === 90, ceilingId);
pass("Anna turns the grid to 90 degrees, and Ben's browser has it");
const ceilingHeight = '#pv-side input[data-key="ceiling-height"]';
await anna.locator(ceilingHeight).fill('1800 mm');
await anna.locator(ceilingHeight).press('Enter');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@level.offset'] === `length:q0:${1800 * 6400}`, ceilingId);
const ceilingLower = await until(ceilingRoomVolume, (v) => v && volumeNumber(v) < volumeNumber(ceilingRoomAfter), 'the room follows the ceiling down');
pass(`Anna lowers the ceiling to 1800 mm, and the room under it follows: ${ceilingLower}`);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), ceilingId);

// Delete and undo, in both browsers.
await anna.mouse.click(ceilingEdge.x, ceilingEdge.y + 2);
await anna.waitForSelector('#pv-side [data-ceiling-element]');
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"]`, { state: 'detached' });
await until(ceilingRoomVolume, (v) => v === ceilingRoomBefore, 'the room is as tall as it was without the ceiling');
pass('Anna deletes the ceiling and it goes in both browsers; the room is its old height again');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.delete');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
await until(ceilingRoomVolume, (v) => v === ceilingLower, 'the room is bounded by the ceiling again');
pass('her undo brings the ceiling back in both browsers, and the room is under it again');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A fresh load agrees.
const ceilingFresh = await signIn('anna');
await ceilingFresh.waitForSelector(`#pv-canvas g.element[data-id="${ceilingId}"] path.ceiling`);
await ceilingFresh.waitForSelector(`#pv-canvas path[data-ceiling-grid-lines="${ceilingId}"]`);
pass('a fresh load draws the ceiling and its grid as the open pages do');
await ceilingFresh.context().close();
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the ceiling's included, matches the server's`);
}

console.log('\n   Detail drawing, in a view');
// Covers: app/tools/annotate/detail.js app/tools/annotate/detail-component.js app/tools/annotate/line.js
//   app/tools/annotate/region.js crates/construct-detailing/ crates/construct-api/src/cloud/detailing.rs
//   app/tools/project/views.js crates/construct-views/ crates/construct-api/src/cloud/views.rs
//   server/src/plan.rs crates/construct-drawing/ crates/construct-styles/ app/tools/architecture/floor.js
//   crates/construct-slabs/ crates/construct-api/src/cloud/floors.rs crates/construct-api/src/cloud/floors/
//   crates/construct-regen/src/slabs.rs crates/construct-regen/src/floor_plan.rs app/tools/annotate/slope.js
//   app/tools/modify/ crates/construct-modify/ crates/construct-api/src/cloud/modify.rs
// Anna and Ben have Level 1's plan open. Anna takes the Filled Region tool, chooses a pattern and
// clicks four corners and presses Enter: both pages have the region, the server lists it with its
// area worked out from the corners (2 m by 1 m is 2.00 m2), and on a server with the geometry
// kernel both draw its pattern. She draws a detail line with the Detail Line tool. Ben opens
// Level 2's plan: it shows none of them, and neither does the server's list for that view; he comes
// back and sees both. Anna picks the region by its edge and changes its pattern, moves it with the
// Move tool by a typed distance, and undoes the move: Ben follows each. A floor she gives a slope
// (1 in 20) is read by the Spot Slope tool: the words beside the mark are the server's, worked out
// from the floor, and Ben's page shows the same. Deleting the line and undoing it are seen by both.
const dtKernel = process.env.STACK_GEOMETRY === 'kernel';
const dtLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const dtGroup = (type) => `#pv-canvas g.dtl[data-detail-type="${type}"]`;
const dtList = (view) => asAnna(`views/${view}/detail`);
const dtTool = async (page, tool) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
  await page.locator(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`).first().click();
  await page.waitForFunction((id) => S.tool === id, tool);
};
const dtLeave = async (page) => {
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
};
// Waits until the detail items the page holds satisfy a test, written as the source of a function
// of the listing (it is read in the page).
const dtHeld = (page, source) =>
  page.waitForFunction((test) => {
    const held = window.spare.detail?.listing;
    // eslint-disable-next-line no-eval
    return Boolean(held) && eval(test)(held);
  }, source);
const dtPick = async (page, x, y, id) => {
  const at = await onPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
  await page.waitForFunction((want) => S.sel === want, id);
};

await toArchitecture(anna);
await toArchitecture(ben);
await anna.click(dtLeaf('Level 1 plan'));
await ben.click(dtLeaf('Level 1 plan'));
const dtViews = await asAnna('views');
const dtView1 = dtViews.find((v) => v.name === 'Level 1 plan').id;
const dtView2 = dtViews.find((v) => v.name === 'Level 2 plan').id;
await anna.waitForFunction((view) => window.spare.openView === view && window.spare.detail?.listing, dtView1);
await ben.waitForFunction((view) => window.spare.openView === view && window.spare.detail?.listing, dtView1);
check((await dtList(dtView1)).regions.length === 0, 'the first view holds no detail items to begin with');

// The Filled Region tool: a pattern from the drawing's table, four corners, Enter.
await dtTool(anna, 'detail-region');
await anna.waitForFunction(() => document.querySelector('#pv-side select[data-key="detail-region-pattern"] option'));
await anna.locator('#pv-side select[data-key="detail-region-pattern"]').selectOption('timber');
for (const [x, y] of [[7000, 9000], [9000, 9000], [9000, 10000], [7000, 10000]]) await clickModel(anna, x, y);
await anna.waitForSelector('#pv-side [data-detail-corners]:has-text("4 picked")');
await anna.keyboard.press('Enter');
await dtHeld(anna, '(l) => l.regions.length === 1');
await dtHeld(ben, '(l) => l.regions.length === 1');
await ben.waitForSelector(dtGroup('region'));
const dtRegion = (await dtList(dtView1)).regions[0];
check(
  dtRegion.kind === 'filled' && dtRegion.pattern === 'timber' && dtRegion.outline.length === 4,
  "Anna's region is a filled one in the pattern she chose, with her four corners, in the server's list",
);
check(dtRegion.area_text === '2.00 m²' && dtRegion.area_exact, `the server works the area out from the corners: ${dtRegion.area_text}`);
check((await anna.locator(dtGroup('region')).getAttribute('data-detail')) === dtRegion.id, "Anna's region is the one Ben's page holds");
if (dtKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.drawn [data-element="${dtRegion.id}"]`, { state: 'attached' });
  pass("the server's drawing of the plan has the region's pattern, in both browsers");
}
await shot(anna, 'anna-filled-region');

// The Detail Line tool: two clicks.
await dtLeave(anna);
await dtTool(anna, 'detail-line');
await clickModel(anna, 9500, 9000);
await clickModel(anna, 11000, 10000);
await dtHeld(ben, '(l) => l.lines.length === 1');
await ben.waitForSelector(dtGroup('line'));
const dtLine = (await dtList(dtView1)).lines[0];
check(dtLine.kind === 'straight' && dtLine.style === 'builtin:standard', 'Anna draws a straight detail line in the standard style, and the server lists it');
await dtLeave(anna);

// Ben opens Level 2's plan: none of it is there, in his page or in the server's list.
await ben.click(dtLeaf('Level 2 plan'));
await ben.waitForFunction((view) => window.spare.openView === view && window.spare.detail?.listing && window.spare.detail.wanted.endsWith(`/${view}`), dtView2);
check((await ben.locator('#pv-canvas g.dtl').count()) === 0, "Level 2's plan shows none of Level 1's detail items");
const dtElsewhere = await dtList(dtView2);
check(
  dtElsewhere.regions.length === 0 && dtElsewhere.lines.length === 0,
  "the server's list for Level 2 holds none: a detail item is in its own view only",
);
check((await anna.locator(dtGroup('region')).count()) === 1 && (await anna.locator(dtGroup('line')).count()) === 1, "Anna's page, still on Level 1, shows both");
await ben.click(dtLeaf('Level 1 plan'));
await ben.waitForSelector(dtGroup('region'));
await ben.waitForSelector(dtGroup('line'));
pass('Ben comes back to Level 1 and sees the region and the line again');

// Anna picks the region by its edge: its area is the server's, and she changes its pattern.
await dtPick(anna, 8000, 9000, dtRegion.id);
await anna.waitForSelector(`#pv-side [data-detail-region="${dtRegion.id}"] [data-detail-area]`);
check((await anna.locator('#pv-side [data-detail-area]').textContent()) === '2.00 m²', "the palette shows the server's area");
await anna.locator('#pv-side select[data-key="detail-region-own-pattern"]').selectOption('concrete');
await dtHeld(ben, '(l) => l.regions[0].pattern === "concrete"');
check((await dtList(dtView1)).regions[0].pattern === 'concrete', 'the region changes its pattern: Ben and the server hold the new one');

// The Move tool takes the region 1000 mm along the plan, as one step; undone, it is back.
const dtCorner = async () => (await dtList(dtView1)).regions[0].outline[0].x;
const dtWas = await dtCorner();
await mdTool(anna, 'move');
await anna.locator(mdField('distance')).fill('1000 mm');
await anna.locator(mdField('angle')).fill('0');
await anna.click('#pv-side [data-act="stackmodifyapply"]');
await dtHeld(ben, `(l) => l.regions[0].outline[0].x !== "${dtWas}"`);
const dtMoved = await dtCorner();
check(Number(dtMoved.split(':').pop()) - Number(dtWas.split(':').pop()) === 1000 * 6400, 'the Move tool moves the region by exactly 1000 mm, and Ben holds it');
check((await dtList(dtView1)).regions[0].area_text === '2.00 m²', 'a move leaves its area as it was');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await dtHeld(ben, `(l) => l.regions[0].outline[0].x === "${dtWas}"`);
check((await dtCorner()) === dtWas, "Anna's undo takes the whole move back in one step");

// The Spot Slope tool reads a floor with a slope: 1 in 20 along its arrow.
await dtLeave(anna);
await anna.evaluate(() => {
  const at = (id, x, y) => ({ id, at: [`${x}`, `${y}`] });
  const corners = [at('s0', 7000, -2300), at('s1', 10000, -2300), at('s2', 10000, -500), at('s3', 7000, -500)];
  window.spare.edit('floor.create', { element: 'F-dt', type: 'floor-concrete-200', level: window.spare.level, boundary: { outer: corners } });
});
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('F-dt'));
await anna.evaluate(() => {
  window.spare.edit('floor.slope', { element: 'F-dt', slope: { tail: ['7000', '-2300'], head: ['10000', '-2300'], at_tail: '0', gradient: { rise: 1, run: 20 } } });
});
await anna.waitForFunction(() => window.spare.pending.length === 0);
await ben.waitForFunction(() => window.spare.elements.has('F-dt'));
await dtTool(anna, 'detail-slope');
await clickModel(anna, 8500, -1400);
await dtHeld(ben, '(l) => l.slopes.length === 1 && l.slopes[0].reading');
const dtSlope = (await dtList(dtView1)).slopes[0];
check(dtSlope.face === 'F-dt' && dtSlope.reading.rise_over_run === '1/20', `the server reads the floor's slope at the point: ${dtSlope.reading.text}`);
for (const page of [anna, ben]) {
  await page.waitForSelector(`${dtGroup('slope')} text[data-slope-words="value"]`);
  check((await page.locator(`${dtGroup('slope')} text[data-slope-words="value"]`).textContent()) === dtSlope.reading.text, "the words beside the mark are the server's, the same in both browsers");
}
// A flat floor refuses the mark, in the server's words, under the tool's options.
await anna.evaluate(() => {
  const at = (id, x, y) => ({ id, at: [`${x}`, `${y}`] });
  const corners = [at('f0', 11000, -2300), at('f1', 13000, -2300), at('f2', 13000, -500), at('f3', 11000, -500)];
  window.spare.edit('floor.create', { element: 'F-flat', type: 'floor-concrete-200', level: window.spare.level, boundary: { outer: corners } });
});
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('F-flat'));
await clickModel(anna, 12000, -1400);
await anna.waitForSelector('#pv-side [data-problem="detail-slope"]');
check(
  /flat/.test(await anna.locator('#pv-side [data-problem="detail-slope"]').textContent()),
  'a flat floor refuses the mark, and the server says it is flat',
);
await dtLeave(anna);

// Delete takes a picked line; one undo brings it back; Ben follows.
await dtPick(anna, 10250, 9500, dtLine.id);
await anna.keyboard.press('Delete');
await dtHeld(ben, '(l) => l.lines.length === 0');
check((await dtList(dtView1)).lines.length === 0 && (await ben.locator(dtGroup('line')).count()) === 0, 'Delete removes the line: the server and both pages have none');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await dtHeld(ben, '(l) => l.lines.length === 1');
check((await dtList(dtView1)).lines[0].id === dtLine.id, "Anna's undo puts the same line back");
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the detail drawing, matches the server's`);
}
console.log('\n   Notices over the drawing');
// Covers: app/core/problems.js app/core/dialogs.js app/tools/architecture/curtain.js
//   crates/construct-curtain/ crates/construct-api/src/cloud/curtains.rs
//   crates/construct-regen/src/curtains.rs crates/construct-regen/src/curtain_plan.rs
// A notice the page shows (a toast) never takes a click meant for the drawing under it: the click
// lands on the element, and only a link or a button inside the notice takes clicks itself. One of
// these toasts took Anna's click on a curtain wall for days before it was found.
const noticeSpot = await anna.evaluate(() => {
  const view = document.querySelector('#pv-canvas').getBoundingClientRect();
  for (const body of document.querySelectorAll('#pv-canvas g.element[data-id] .body')) {
    const r = body.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const inside = x > view.x + 60 && x < view.right - 60 && y > view.y + 60 && y < view.bottom - 60;
    if (inside && document.elementFromPoint(x, y)?.closest('g.element')?.dataset.id === body.closest('g.element').dataset.id) {
      return { id: body.closest('g.element').dataset.id, x, y };
    }
  }
  return null;
});
check(noticeSpot !== null, 'an element stands in the open plan with nothing over its middle');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => !S.sel);
// The notice is put over the element's middle, as the page shows it over the plan's lower middle.
const noticeOver = await anna.evaluate(
  ([x, y]) => {
    toast('<a href="#notice-link">A link in the notice</a> and some words over the drawing.');
    const note = document.getElementById('toast');
    note.style.bottom = 'auto';
    note.style.top = `${y - 14}px`;
    note.style.left = `${x}px`;
    const r = note.getBoundingClientRect();
    const hit = document.elementFromPoint(x, y);
    return {
      covers: r.x < x && x < r.right && r.y < y && y < r.bottom,
      hitsNotice: note.contains(hit),
      link: getComputedStyle(note.querySelector('a')).pointerEvents,
    };
  },
  [noticeSpot.x, noticeSpot.y],
);
check(noticeOver.covers && !noticeOver.hitsNotice, 'a notice over the drawing lets the pointer through to what is under it');
check(noticeOver.link === 'auto', 'a link inside the notice still takes clicks');
await anna.mouse.click(noticeSpot.x, noticeSpot.y);
await anna.waitForFunction((id) => S.sel === id, noticeSpot.id);
pass('a click on an element under a notice selects the element');
await anna.evaluate(() => {
  const note = document.getElementById('toast');
  note.hidden = true;
  note.removeAttribute('style');
});
console.log('\n   Text notes: the server lays the lines out, both browsers draw them in its font');
// Covers: app/tools/annotate/text.js crates/construct-text/ crates/construct-api/src/cloud/text.rs
//   server/src/fonts.rs app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/
// Anna writes a note in Level 1's plan by dragging a box for its width (on paper, at the view's
// scale) and typing, then makes the width exactly 15 mm. The server breaks it into lines with the
// advances of Roboto, which both pages load as their own font; the lines are checked by hand
// against the font (2.5 mm text: "hello wide" is 4475 thousandths of 16,000 steps), and both
// browsers draw those lines, in that font, in the size and place the view's scale gives. She edits
// the words in place, makes the style bold (a different file, wider advances) and larger, and
// changes the view's scale: the lines never change and the drawing follows. She adds a leader that
// ends on a door Ben then drags: the end goes with the wall in both browsers. She drags the note
// and deletes it.
const txView = 'VP-1';
// An answer that is not the listing fails the wait at once with its status, the request's ID (the
// server's lines for it carry that ID) and the start of what came back: the page's text tool does
// not ask again after one either.
const txUntil = (page, path, source) =>
  page.waitForFunction(
    async ([url, test]) => {
      const answer = await fetch(url);
      const text = await answer.text();
      try {
        if (!answer.ok) throw new Error('not a 2xx answer');
        // eslint-disable-next-line no-eval
        return eval(test)(JSON.parse(text));
      } catch (e) {
        throw new Error(`${url} answered HTTP ${answer.status} (request ${answer.headers.get('x-request-id')}): ${text.slice(0, 300)} (${e.message})`);
      }
    },
    [`${model}/${path}`, source],
    { polling: 250 },
  );
const txListing = () => asAnna(`views/${txView}/text`);
const txGroup = '#pv-canvas g.note.own';
const txSteps = (text) => Number(text.split(':').pop());
const txMm = (text) => txSteps(text) / 6400;
// What a page drew of the note: each line's words, place, size, weight and the width the browser
// gave it in the font it loaded.
const txDrawn = (page) =>
  page.locator(`${txGroup} text.note-text`).evaluateAll((texts) =>
    texts.map((t) => ({
      text: t.textContent,
      x: Number(t.getAttribute('x')),
      y: Number(t.getAttribute('y')),
      size: t.style.fontSize,
      weight: t.style.fontWeight,
      family: t.style.fontFamily,
      width: t.getComputedTextLength(),
    })),
  );
const txServerLines = async () => (await txListing()).notes[0].laid.lines.map((l) => l.text).join('|');
const txSame = async (words) => {
  const lines = await txServerLines();
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${txGroup}[data-lines="${lines}"]`);
  }
  pass(words);
};
// The browser's own width of line `index` is `expected` plan millimetres (the server's measure), within 3; read until it is,
// since a width is only there once the page has laid the text out in the font.
const txWidthIs = (page, index, expected) =>
  page.waitForFunction(
    ([i, e]) => {
      const t = document.querySelectorAll('#pv-canvas g.note.own text.note-text')[i];
      return Boolean(t) && Math.abs(t.getComputedTextLength() - e) < 3;
    },
    [index, expected],
  );
// A page has drawn the leader's last point where (x, y) is.
const txLeaderAt = (page, [x, y]) =>
  page.waitForFunction(([px, py]) => {
    const line = document.querySelector('#pv-canvas g.note.own polyline.note-leader');
    if (!line) return false;
    const [ex, ey] = line.getAttribute('points').split(' ').at(-1).split(',').map(Number);
    return Math.abs(ex - px) < 0.2 && Math.abs(ey - py) < 0.2;
  }, [x, y]);

for (const page of [anna, ben]) {
  await page.click(viewLeaf('Level 1 plan'));
  await page.waitForFunction((v) => window.spare.openView === v, txView);
}
await anna.evaluate((v) => window.spare.edit('view.set', { view: v, scale: 100 }), txView);
await txUntil(ben, 'views', `(l) => l.find((v) => v.id === "${txView}").scale === 100`);
for (const page of [anna, ben]) {
  await page.waitForFunction((v) => window.spare.views?.find((view) => view.id === v)?.scale === 100, txView);
}
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:text"]').first().click();
await anna.waitForSelector('#hint b:text-is("Text:")');
const txFrom = await onPlan(anna, 6000, 9200);
const txTo = await onPlan(anna, 7500, 9800);
await anna.mouse.move(txFrom.x, txFrom.y);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(txFrom.x + ((txTo.x - txFrom.x) * i) / 10, txFrom.y + ((txTo.y - txFrom.y) * i) / 10);
await anna.mouse.up();
await anna.waitForSelector('#note-edit');
await anna.locator('#note-edit').fill('hello wide world');
await anna.locator('#note-edit').press('Control+Enter');
await anna.waitForSelector(txGroup);
await ben.waitForSelector(txGroup);
const txMade = await txListing();
check(
  txMade.notes.length === 1 && txMade.styles.length === 1 && txMade.styles[0].font === 'Roboto' && txMade.fonts.includes('Roboto') && txMade.laid_out,
  'Anna types a note and the model gets a style in Roboto for it: the server lists one note, laid out',
);
check(Math.abs(txMm(txMade.notes[0].width) - 15) < 0.5, `dragging a box 1500 mm wide at 1:100 gives a wrap width of 15 mm on paper (${txMm(txMade.notes[0].width)} mm)`);
await shot(anna, 'anna-text-note');

// The width exactly, from the palette; then the lines are the font's, worked out by hand.
await anna.waitForSelector('#pv-side input[data-key="note-width"]');
await anna.locator('#pv-side input[data-key="note-width"]').fill('15');
await anna.locator('#pv-side input[data-key="note-width"]').press('Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].width === "length:q0:96000" && l.notes[0].laid.lines.length === 2');
const txLaid = (await txListing()).notes[0].laid;
check(txLaid.lines.map((l) => l.text).join('|') === 'hello wide|world', 'at 15 mm the server breaks "hello wide world" after "wide": 17.98 mm do not fit');
check(
  txLaid.lines[0].width === 'length:q0:71600' && txLaid.lines[1].width === 'length:q0:39488',
  "the lines are 71,600 and 39,488 steps wide: 4475 and 2468 thousandths of the 16,000 steps of 2.5 mm, from Roboto's advances",
);
check(
  txLaid.line_height === 'length:q0:18752' && txLaid.height === 'length:q0:37504' && txLaid.width === 'length:q0:96000',
  'a line is 1172 thousandths of the size, 18,752 steps, and the box 37,504 high and 96,000 wide',
);
await txSame('both browsers draw the lines the server laid out: hello wide, world');
await anna.waitForFunction(() => document.fonts.check("400 16px 'Roboto'"));
await ben.waitForFunction(() => document.fonts.check("400 16px 'Roboto'"));
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(() => [...document.querySelectorAll('#pv-canvas g.note.own text.note-text')].every((t) => t.getComputedTextLength() > 0));
  const drawn = await txDrawn(page);
  check(
    drawn.length === 2 && drawn.every((t) => t.size === '250px' && t.family.includes('Roboto') && t.weight === '400'),
    `${who}'s page draws 2.5 mm text at 1:100 as 250 mm in Roboto`,
  );
  check(Math.abs(drawn[1].y - drawn[0].y - 293) < 0.2, `${who}'s second line is one line height, 293 mm at 1:100, below the first`);
  await txWidthIs(page, 0, 1118.75);
  await txWidthIs(page, 1, 617);
  pass(`${who}'s browser sets the words in the font it was given at the width the server measured (1118.75 and 617 mm, within 3 mm)`);
}

// She types in the note in place (a double click on it, with the select tool) and Ben sees the words.
await anna.keyboard.press('Escape');
const txHit = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.dblclick(txHit.x + txHit.width / 2, txHit.y + txHit.height / 2);
await anna.waitForSelector('#note-edit');
check((await anna.locator('#note-edit').inputValue()) === 'hello wide world', "a double click opens the note's words in place");
await anna.locator('#note-edit').fill('hello wide world\nsecond paragraph here');
await anna.locator('#note-edit').press('Control+Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].lines.length === 2');
await txSame('the new words are laid out by the server and drawn by both browsers as it broke them');

// Bold is another file of the font: the first line is 4550 thousandths wide, not 4475.
await anna.locator('#pv-side input[data-key^="style-bold:"]').check();
await txUntil(anna, `views/${txView}/text`, '(l) => l.styles[0].bold === true && l.notes[0].laid.lines[0].width === "length:q0:72800"');
await txSame('the style made bold: the server measures in Roboto Bold, 72,800 steps for "hello wide", and both browsers draw the same lines');
for (const page of [anna, ben]) {
  await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontWeight === '700');
  // The bold file is a font of its own: measured once the browser has it.
  await page.waitForFunction(() => document.fonts.check("700 16px 'Roboto'") && [...document.querySelectorAll('#pv-canvas g.note.own text.note-text')].every((t) => t.getComputedTextLength() > 0));
  await txWidthIs(page, 0, 1137.5);
  pass('the bold line is 1137.5 mm wide in the browser, within 3 mm: the width the server measured');
}

// The size on paper is the style's; the view's scale turns it into the plan's millimetres.
await anna.locator('#pv-side input[data-key^="style-size:"]').fill('5');
await anna.locator('#pv-side input[data-key^="style-size:"]').press('Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.styles[0].size === "length:q0:32000"');
await txSame('the style at 5 mm: both browsers draw the lines the server broke at that size');
for (const page of [anna, ben]) await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontSize === '500px');
const txLinesAt100 = await txServerLines();
await anna.evaluate((v) => window.spare.edit('view.set', { view: v, scale: 50 }), txView);
await txUntil(ben, 'views', `(l) => l.find((v) => v.id === "${txView}").scale === 50`);
for (const page of [anna, ben]) {
  await page.waitForFunction((v) => window.spare.views?.find((view) => view.id === v)?.scale === 50, txView);
}
for (const page of [anna, ben]) await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontSize === '250px');
check((await txServerLines()) === txLinesAt100, 'the view at 1:50: the same lines (they are on paper), drawn half the size on the plan');

// A leader on an element: it follows the element when the element moves. The door D-101 is placed
// by its own placement, which a drag changes (a wall's ends are its recipe's, not its placement).
const txEl = 'D-101';
const txElPlacement = (page) =>
  page.evaluate((id) => {
    const { x, y } = window.spare.elements.get(id).el.placement;
    return [x, y];
  }, txEl);
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const txBox = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.click(txBox.x + txBox.width / 2, txBox.y + txBox.height / 2);
await anna.waitForSelector('#pv-side [data-act="stacktextleaderadd"]');
await anna.click('#pv-side [data-act="stacktextleaderadd"]');
const txElBox = await box(anna, txEl);
await anna.mouse.click(txElBox.x + txElBox.width / 2, txElBox.y + txElBox.height / 2);
await txUntil(anna, `views/${txView}/text`, `(l) => l.notes[0].leaders.length === 1 && l.notes[0].leaders[0].element === "${txEl}"`);
const txLeader = async () => (await txListing()).notes[0].leaders[0];
const txEnd = async () => (await txLeader()).points.at(-1).map(txMm);
check((await txLeader()).follows === true, 'the leader ends on the door and follows it');
const txEndBefore = await txEnd();
const txPlaceBefore = await txElPlacement(anna);
for (const page of [anna, ben]) await txLeaderAt(page, txEndBefore);
pass('both browsers draw the leader to the point the server lists');

// Ben drags the door; the end of Anna's leader goes with it.
await ben.keyboard.press('Escape');
await drag(ben, txEl, 0, 60);
await ben.mouse.up();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(
  ([id, x, y]) => {
    const { x: px, y: py } = window.spare.elements.get(id).el.placement;
    return px !== x || py !== y;
  },
  [txEl, ...txPlaceBefore],
);
// The drag sends its moves as it goes: read once the door and the end have stopped.
let txPlaceAfter = await txElPlacement(anna);
let txEndAfter = await txEnd();
for (let tries = 0, still = 0; tries < 100 && still < 4; tries += 1) {
  await anna.waitForTimeout(250);
  const place = await txElPlacement(anna);
  const end = await txEnd();
  still = place[1] === txPlaceAfter[1] && end[1] === txEndAfter[1] ? still + 1 : 0;
  txPlaceAfter = place;
  txEndAfter = end;
}
const txMoved = [txPlaceAfter[0] - txPlaceBefore[0], txPlaceAfter[1] - txPlaceBefore[1]];
check(txMoved[1] > 100, `Ben drags the door ${txMoved[1]} mm`);
check(
  Math.abs(txEndAfter[0] - txEndBefore[0] - txMoved[0]) < 0.01 && Math.abs(txEndAfter[1] - txEndBefore[1] - txMoved[1]) < 0.01,
  "the leader's end moved exactly as far as the door did, in the server's listing",
);
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await txLeaderAt(page, txEndAfter);
  pass(`${who}'s browser draws the leader's end where the door took it`);
}

// She drags the note by its box; the anchor moves by whole millimetres and Ben's page draws it there.
const txAnchorBefore = (await txListing()).notes[0];
const txAt = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.move(txAt.x + txAt.width / 2, txAt.y + txAt.height / 2);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(txAt.x + txAt.width / 2 + 6 * i, txAt.y + txAt.height / 2 - 3 * i);
await anna.mouse.up();
await txUntil(anna, `views/${txView}/text`, `(l) => l.notes[0].x !== "${txAnchorBefore.x}"`);
const txAnchorAfter = (await txListing()).notes[0];
check(txMm(txAnchorAfter.x) > txMm(txAnchorBefore.x) && txMm(txAnchorAfter.y) < txMm(txAnchorBefore.y), 'dragging the note moves its anchor right and up, as the pointer went');
for (const page of [anna, ben]) {
  await page.waitForFunction(([x, y]) => {
    const g = document.querySelector('#pv-canvas g.note.own');
    return g && Math.abs(Number(g.dataset.x) - x) < 0.01 && Math.abs(Number(g.dataset.y) - y) < 0.01;
  }, [txMm(txAnchorAfter.x), txMm(txAnchorAfter.y)]);
}
pass('both browsers draw the note at the anchor the server holds');

// The leader goes, then the note with the Delete key.
await anna.click('#pv-side [data-act="stacktextleaderremove"]');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].leaders.length === 0');
await anna.keyboard.press('Delete');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes.length === 0 && l.styles.length === 1');
for (const page of [anna, ben]) await page.waitForSelector(txGroup, { state: 'detached' });
pass('Anna deletes the note with the Delete key: it goes from both browsers and its style stays');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, after the text notes, matches the server's`);
}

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

console.log("\n   Doors at a wall's top, end and height");
// Covers: app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall strip 200 mm high in clear ground and puts a 900 by 2100 door through it with
// the family tool: nothing of the strip is left over the door, and the server takes it. She puts
// another over the strip's end; the wall is cut to its end. Each she sets exactly along the wall
// in its properties, and the wall's area, as the server reads it, is what the doors leave: 3000 by
// 200 = 0.60 m², less 900 x 200 = 0.42 m², less the 650 mm of the second inside the strip, 0.29
// m². Her undos take the second door away and her redos put it back. She draws a wall
// 3000 mm high below it; Ben places a door on it at a height of 1000 mm above its base, typed in
// the family tool, so its head passes the wall's top: 9.00 m² less 900 x 2000 = 7.20 m². He lowers
// it to 500 mm in its properties (7.11 m²), and his undo raises it again. On the kernel's run the
// server cuts each wall and names only the faces each door makes inside it; the stand-in cuts
// nothing, and both builders take the same doors. Each body the pages build is the server's.
await anna.keyboard.press('Escape');
await ben.keyboard.press('Escape');
// Both on the floor plan of Level 1 (the section before left them on Level 2's), in Architecture.
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l1"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
}
await cwHome(anna);
await cwHome(ben);
// A change of level makes a page drop its pieces and load the level's again, one by one, each once
// it is built (slower on the kernel's run): what it holds and draws is read only once that has
// settled, the same set of pieces for three reads half a second apart.
const oeSettled = async (page, name) => {
  let last = '';
  let same = 0;
  for (let tries = 0; tries < 120 && same < 3; tries += 1) {
    const now = await page.evaluate(() => JSON.stringify([...window.spare.elements.keys()].sort()));
    same = now === last ? same + 1 : 0;
    last = now;
    await page.waitForTimeout(500);
  }
  check(same >= 3, `${name}'s page has loaded Level 1's pieces`);
  return JSON.parse(last);
};
const oeKnown = [...new Set([...(await oeSettled(anna, 'Anna')), ...(await oeSettled(ben, 'Ben'))])];
// Clear ground on Anna's plan: the first place on a 250 mm grid, inside the plan's view, where
// nothing that stands on the level (a wall, a door, a window, a column, a stair, a railing) comes
// within 500 mm of a rectangle 3000 by 1500 mm. A floor, a room or an area under it is no bar.
const oeSeek = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const r = svg.getBoundingClientRect();
  const back = svg.getScreenCTM().inverse();
  const toModel = (x, y) => {
    const p = svg.createSVGPoint();
    p.x = x;
    p.y = y;
    const m = p.matrixTransform(back);
    return [m.x, m.y];
  };
  const [ax, ay] = toModel(r.left + 60, r.top + 60);
  const [bx, by] = toModel(r.right - 60, r.bottom - 60);
  const [x0, x1, y0, y1] = [Math.min(ax, bx), Math.max(ax, bx), Math.min(ay, by), Math.max(ay, by)];
  // What this plan draws: an element of another level is not in its way.
  const drawn = new Set([...document.querySelectorAll('#pv-canvas g.element[data-id]')].map((g) => g.getAttribute('data-id')));
  const standing = /^(wall\.|door\.|family\.|column|stair|railing|opening\.wall|block)/;
  // Each one's box as the plan draws it (on the kernel's run a shape may still be on its way).
  const boxes = [];
  for (const g of document.querySelectorAll('#pv-canvas g.element[data-id]')) {
    const piece = window.spare.elements.get(g.getAttribute('data-id'));
    if (!standing.test(piece?.el?.recipe?.op ?? '')) continue;
    const s = g.getBoundingClientRect();
    if (s.width === 0 && s.height === 0) continue;
    const [px, py] = toModel(s.left, s.top);
    const [qx, qy] = toModel(s.right, s.bottom);
    boxes.push([Math.min(px, qx), Math.min(py, qy), Math.max(px, qx), Math.max(py, qy)]);
  }
  const clear = (sx, sy) =>
    boxes.every(([bx0, by0, bx1, by1]) => bx1 < sx - 500 || bx0 > sx + 3500 || by1 < sy - 500 || by0 > sy + 2000);
  for (let sy = Math.ceil(y0 / 250) * 250; sy + 1500 <= y1; sy += 250) {
    for (let sx = Math.ceil(x0 / 250) * 250; sx + 3000 <= x1; sx += 250) {
      if (clear(sx, sy)) return { at: [sx, sy] };
    }
  }
  return { at: null, view: [x0, x1, y0, y1].map(Math.round), standing: boxes.length, drawn: drawn.size };
});
check(oeSeek.at !== null, `there is clear ground on Anna's plan for two walls: ${JSON.stringify(oeSeek)}`);
const [oeX, oeY] = oeSeek.at;
const oeArea = async (wall) => (await asAnna(`parameters/${wall}`)).parameters.find((p) => p.id === 'wall.area')?.shown;
// The walls a page holds that are not among `known`, each with its line as the server filled it.
const oeNewWalls = (page, known) =>
  page.evaluate((k) => {
    const steps = (text) => Number(String(text).split(':').pop()) / 6400;
    return [...window.spare.elements.values()]
      .filter((p) => p.el.recipe.op === 'wall.layered' && !k.includes(p.el.id))
      .map((p) => {
        const args = p.fill?.recipe?.args;
        const { x, y } = p.el.placement;
        const line = args?.start ? [...args.start.map(steps), ...args.end.map(steps)] : null;
        return { id: p.el.id, line: line && [line[0] + x, line[1] + y, line[2] + x, line[3] + y] };
      });
  }, known);
// The wall a page holds along `want`, once the server has filled it there: found by its line, so
// a wall another section left in a page (of another level) is never taken for it.
const oeWallAlong = async (page, name, known, want) => {
  for (let tries = 0; tries < 300; tries += 1) {
    const found = (await oeNewWalls(page, known)).find((w) => w.line && mdSame(w.line, want));
    if (found) return found.id;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${name}'s page holds a wall along ${want.join(', ')}; its new walls: ${JSON.stringify(await oeNewWalls(page, known))}`);
};
const oeDraw = async (y, height, known) => {
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForSelector(wallTopField);
  // No first point is held from before: the wall runs from Anna's first click.
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend);
  await anna.locator(wallTopField).selectOption({ value: '' });
  await anna.waitForSelector('#pv-side input[data-key="wall-height"]');
  await anna.locator('#pv-side input[data-key="wall-height"]').fill(height);
  await anna.locator('#pv-side input[data-key="wall-height"]').press('Enter');
  const from = await onPlan(anna, oeX, y);
  const to = await onPlan(anna, oeX + 3000, y);
  await anna.mouse.click(from.x, from.y);
  await anna.mouse.click(to.x, to.y);
  await anna.keyboard.press('Escape');
  const want = [oeX, y, oeX + 3000, y];
  const wall = await oeWallAlong(anna, 'Anna', known, want);
  check((await oeWallAlong(ben, 'Ben', known, want)) === wall, `the wall Anna drew ${height} high is in Ben's page`);
  return wall;
};
const oeFamilyOn = (page, wall, known) =>
  page.evaluate(([w, k]) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === w && !k.includes(p.el.id))?.el.id ?? null, [wall, known]);
// The family tool with the library's single swing door, 900 by 2100, at `up` above the wall's base.
const oeDoorTool = async (page, up) => {
  await page.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
  await page.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
  await page.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Single swing door' });
  await page.waitForSelector('#pv-side select[data-key="family-type"] option', { state: 'attached' });
  await page.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '900 x 2100' });
  await page.locator('#pv-side input[data-key="family-tool-up"]').fill(up);
  await page.locator('#pv-side input[data-key="family-tool-up"]').press('Enter');
};
// A door placed with the family tool by a click `along` the wall at `y`, then set exactly along it
// in its properties; it is let go of after.
const oePlace = async (page, other, wall, y, along) => {
  const known = await page.evaluate(() => [...window.spare.elements.keys()]);
  await mdClick(page, oeX + along, y + 30);
  const door = await mdUntil(() => oeFamilyOn(other, wall, known), (id) => id !== null, `the door placed on ${wall} is in both pages`);
  await page.keyboard.press('Escape');
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, door);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-family-properties="${door}"] input[data-key="family-along"]`);
  await page.locator('#pv-side input[data-key="family-along"]').fill(`${along} mm`);
  await page.locator('#pv-side input[data-key="family-along"]').press('Enter');
  const alongIs = (id) => window.spare.elements.get(id)?.el.props['@host.along'];
  await mdUntil(() => other.evaluate(alongIs, door), (stored) => stored === `length:q0:${along * 6400}`, `the door is ${along} mm along its wall in both pages`);
  return door;
};
// On the kernel's run, the faces door `door` makes in `wall`, as the server names them.
const oeFaces = async (wall, door) =>
  ((await asAnna(`shape/${wall}`)).built?.result?.shape?.names ?? []).filter((n) => n.role.startsWith(`tool(${door}).`)).map((n) => n.role.slice(`tool(${door}).`.length)).sort();
const oeKernel = process.env.STACK_GEOMETRY === 'kernel';

// The strip, 200 mm high, and a door through it.
const oeStrip = await oeDraw(oeY, '200 mm', oeKnown);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.60 m²', 'the strip is 3000 by 200 mm, 0.60 m²');
await oeDoorTool(anna, '0 mm');
const oeThrough = await oePlace(anna, ben, oeStrip, oeY, 1500);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.42 m²', 'the door through the strip takes 900 by 200 mm of it, to 0.42 m²');
if (oeKernel) {
  await mdUntil(() => oeFaces(oeStrip, oeThrough), (faces) => JSON.stringify(faces) === '["jamb.end","jamb.start"]', 'the server cuts the strip through, the door making only its jambs');
}
pass("Anna's door through the 200 mm wall strip is taken: nothing of the strip is over it, and its area is 0.42 m²");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), oeThrough);

// A second door over the strip's end: 650 mm of it inside.
await oeDoorTool(anna, '0 mm');
const oeAtEnd = await oePlace(anna, ben, oeStrip, oeY, 2800);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.29 m²', 'the door over the end takes 650 by 200 mm more, to 0.29 m²');
if (oeKernel) {
  await mdUntil(() => oeFaces(oeStrip, oeAtEnd), (faces) => JSON.stringify(faces) === '["jamb.start"]', 'the door over the end makes no jamb past it, and no head');
}
pass("Anna's door over the strip's end is taken: the wall is cut to its end, 0.29 m² left");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Her undos take the second door away: its move along the wall (when her click had not put it
// exactly there already, so there was one) and its placing; as many redos put it back.
const oeStep = (page, way) => page.evaluate((w) => (window.spare.pending.length === 0 ? window.spare.steps[w]?.cmd ?? null : 'pending'), way);
const oeUndone = [];
while (await anna.evaluate((id) => window.spare.elements.has(id), oeAtEnd)) {
  const cmd = await mdUntil(() => oeStep(anna, 'undo'), (c) => c === 'family.move' || c === 'family.place', "Anna's last step is the second door's");
  check(oeUndone.length < 2 && !oeUndone.includes(cmd), `one undo for each of the door's steps: ${[...oeUndone, cmd].join(', ')}`);
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  oeUndone.push(cmd);
  // Her page drops the door, and reads her steps again, only when the undo's entry reaches it; the
  // server's acknowledgement may come first and empty her pending edits, and Ben's page may have
  // the entry before hers. Without the wait on her own page the loop read her old steps (#1546).
  if (cmd === 'family.place') {
    await ben.waitForFunction((id) => !window.spare.elements.has(id), oeAtEnd);
    await anna.waitForFunction((id) => !window.spare.elements.has(id), oeAtEnd);
  } else await mdUntil(() => oeStep(anna, 'undo'), (c) => c === 'family.place', 'the move is undone');
}
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.42 m²', 'without the second door the strip is 0.42 m² again');
pass(`Anna's undos (${oeUndone.join(', ')}) take the door over the end away, in Ben's page too`);
// A redo is the server's: it redoes her last undo (the step it lists is that undo, `edit.undo`).
for (const cmd of [...oeUndone].reverse()) {
  await mdUntil(() => oeStep(anna, 'redo'), (c) => c === 'edit.undo', `Anna has an undo to redo, the door's ${cmd}`);
  await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
  if (cmd === 'family.place') await anna.waitForFunction((id) => window.spare.elements.has(id), oeAtEnd);
  else await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.along'] === `length:q0:${2800 * 6400}`, oeAtEnd);
}
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.along'] === `length:q0:${2800 * 6400}`, oeAtEnd);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.29 m²', 'the redos put it back, 0.29 m²');
pass('and her redos put it back where she set it');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A wall 3000 mm high, and Ben's raised door on it: placing a door writes the door alone, so Ben
// may place it on the wall Anna has just drawn; he touches nothing else of hers.
const oeTall = await oeDraw(oeY + 1500, '3000 mm', await anna.evaluate(() => [...window.spare.elements.keys()]));
await mdUntil(() => oeArea(oeTall), (shown) => shown === '9.00 m²', 'the tall wall is 3000 by 3000 mm, 9.00 m²');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await cwHome(ben);
await oeDoorTool(ben, '1000 mm');
const oeRaised = await oePlace(ben, anna, oeTall, oeY + 1500, 1500);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.props['@host.up'], oeRaised)) === `length:q0:${1000 * 6400}`,
  "Ben's door stands 1000 mm above its wall's base, as he typed it in the family tool",
);
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.20 m²', "the raised door's head passes the top: 900 by 2000 mm of it inside, 7.20 m² left");
if (oeKernel) {
  await mdUntil(() => oeFaces(oeTall, oeRaised), (faces) => JSON.stringify(faces) === '["jamb.end","jamb.start","sill"]', 'the raised door makes its jambs and its sill, no head');
}
pass("Ben's raised door is taken at its height, its head through the wall's top");
await ben.waitForSelector(`#pv-side [data-family-properties="${oeRaised}"] input[data-key="family-up"]`);
await ben.locator('#pv-side input[data-key="family-up"]').fill('500 mm');
await ben.locator('#pv-side input[data-key="family-up"]').press('Enter');
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.11 m²', 'lowered to 500 mm the door is all inside, 7.11 m² left');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.up'] === `length:q0:${500 * 6400}`, oeRaised);
pass("Ben lowers the door to 500 mm in its properties; Anna's page has it there");
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'family.move');
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.up'] === `length:q0:${1000 * 6400}`, oeRaised);
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.20 m²', "Ben's undo raises it to 1000 mm again");
pass("Ben's undo raises the door to 1000 mm again, in Anna's page too");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await mdBodiesMatch([oeStrip, oeTall, oeThrough, oeAtEnd, oeRaised], 'with doors at their walls\' edges');
await shot(anna, 'anna-opening-edges');

console.log('\n   Columns of an odd size');
// Covers: app/tools/architecture/column.js crates/construct-columns/
//   crates/construct-api/src/cloud/columns.rs crates/construct-regen/src/columns.rs
//   crates/construct-regen/src/column_plan.rs crates/construct-types/ crates/construct-materials/
//   crates/construct-regen/src/catalog.rs app/tools/architecture/room.js crates/construct-rooms/
//   crates/construct-spatial/ crates/construct-api/src/cloud/rooms.rs
//   crates/construct-api/src/cloud/spaces.rs crates/construct-regen/src/rooms.rs
//   crates/construct-regen/src/room_plan.rs app/tools/project/schedules.js crates/construct-schedules/
//   crates/construct-api/src/cloud/schedules.rs
// Piece A109. On Level 2's plan, Anna makes a column type of an odd number of grid steps each way,
// 400.00015625 by 300.00046875 mm (2,560,001 by 1,920,003 steps), through the page's own edit path,
// and places one in the west room: the server builds it from its edges, each size exactly the
// type's, and both browsers draw it and build its body as the server does. Ben makes a schedule of
// columns from the project browser and it lists the odd column. Anna picks the column and ticks its
// Room Bounding: the server takes its section out of the room's area, which both browsers tag; her
// undo gives the area back, and her next undo takes the column away in both browsers. Nobody changes
// what the other touched in the last 30 s without the other letting go first.
{
const osModel = '/api/projects/example-1/models/arch-model';
const osAsAnna = (path) => anna.evaluate((url) => fetch(url).then((r) => r.json()), `${osModel}/${path}`);
const osAs = (page, path) => page.evaluate((url) => fetch(url).then((r) => r.json()), `${osModel}/${path}`);
const osUntil = async (read, ok, label) => {
  for (let tries = 0; tries < 80; tries += 1) {
    const found = await read();
    if (ok(found)) return found;
    await ben.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${label}`);
};
const osBox = async (page, id) => {
  const drawn = page.locator(`g.element[data-id="${id}"] .body`);
  for (let tries = 0; tries < 20; tries += 1) {
    await drawn.first().waitFor({ state: 'visible' });
    const found = await drawn.first().boundingBox();
    if (found) return found;
  }
  throw new Error(`${id} never stayed drawn long enough to find its box`);
};
const osClickOn = async (page, id) => {
  const at = await osBox(page, id);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
};
const osTagIs = (page, id, text) =>
  page.waitForFunction(
    ([selector, want]) => document.querySelector(selector)?.textContent === want,
    [`#pv-canvas g.room-tag[data-room-tag="${id}"] text.room-area`, text],
  );
const osRoom = () => osAsAnna('filled/RB-1');
const osArea = (view) => Number.parseFloat(view.room.area);
const osTick = '#pv-side input[data-key="room-bounding"]';
const osTable = '#stack-sched table[data-schedule-table]';
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-205"]');
  await page.keyboard.press('Escape');
}
// The west room of the room bounding section (placed again if this run started here without it).
if (!(await osRoom()).room) {
  await anna.evaluate(() =>
    window.spare.edit('room.place', { element: 'RB-1', name: 'West', number: 'B1', level: '2', at: ['3000', '4000'], height: '2700 mm' }),
  );
}
const osWhole = (await osUntil(osRoom, (view) => view.room?.state === 'enclosed', 'the west room is enclosed')).room.area;

// Anna makes the type and places a column of it.
await anna.evaluate(() =>
  window.spare.edit('column.type.create', {
    type: 'column-odd',
    name: 'Concrete 400.00015625 x 300.00046875',
    material: 'concrete-regular',
    section: { kind: 'rect', width: '400.00015625 mm', depth: '300.00046875 mm' },
  }),
);
const osType = (await osUntil(() => osAsAnna('columns'), (view) => view.types.some((t) => t.id === 'column-odd'), 'the server makes the odd type')).types.find(
  (t) => t.id === 'column-odd',
);
check(
  osType.width === '400.00015625 mm' && osType.depth === '300.00046875 mm',
  'Anna makes a column type of 400.00015625 by 300.00046875 mm, an odd number of grid steps each way, and the server holds both sizes exactly',
);
await anna.evaluate(() =>
  window.spare.edit('column.place', { element: 'OS-col', type: 'column-odd', level: '2', at: ['2000', '6000'], height: '2700 mm' }),
);
for (const page of [anna, ben]) await page.waitForFunction(() => window.spare.elements.get('OS-col')?.shape);
await anna.waitForFunction(() => window.spare.pending.length === 0);
const osRow = await osUntil(
  async () => (await osAsAnna('columns')).columns.find((c) => c.id === 'OS-col'),
  (c) => c?.state === 'built',
  'the server builds the odd column',
);
check(osRow.type === 'column-odd' && osRow.height === '2700 mm', 'the server builds the column of the odd type, 2700 mm high');
// Its ring, as the server fills it for both browsers: 2,560,001 steps along x and 1,920,003 along y.
for (const page of [anna, ben]) {
  const ring = (await osAs(page, 'filled/OS-col')).recipe.args.ring;
  const span = (axis) => Math.max(...ring.map((p) => p[axis])) - Math.min(...ring.map((p) => p[axis]));
  check(ring.length === 4 && span(0) === 2560001 && span(1) === 1920003, "its section is 2,560,001 by 1,920,003 grid steps face to face, the type's sizes exactly");
  await page.waitForSelector('g.element[data-id="OS-col"] .body.column.column-cut');
}
pass("both browsers draw the odd column cut, and its section is exactly its type's");
await shot(ben, 'ben-odd-column');

// Ben makes a schedule of columns: it lists the odd column.
await ben.locator('#browser [data-key="new-schedule-name"]').fill('Odd columns');
await ben.locator('#browser [data-key="new-schedule-category"]').selectOption({ label: 'Columns' });
await ben.locator('#browser [data-act="stacknewschedule"]').click();
await ben.waitForSelector(`${osTable} tr[data-row="OS-col"]`);
check(
  (await ben.locator(`${osTable} tr[data-row="OS-col"]`).textContent()).includes('OS-col'),
  "Ben's schedule of columns has a row for the odd column, by its name",
);
pass("Ben's schedule of columns lists the odd column");
await ben.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await ben.waitForSelector('#dlg', { state: 'hidden' });
const osSchedule = (await osAsAnna('schedules')).find((s) => s.name === 'Odd columns');
await ben.locator(`#browser [data-act="stackscheddelete"][data-a="${osSchedule.id}"]`).click();
await anna.waitForFunction(() => ![...document.querySelectorAll('#browser [data-act="stackschedule"] span')].some((s) => s.textContent === 'Odd columns'));

// Anna picks the column and ticks its Room Bounding: its section is taken out of the room.
await anna.keyboard.press('Escape');
await osClickOn(anna, 'OS-col');
await anna.waitForSelector(`${osTick}:not(:checked)`);
await anna.locator(osTick).check();
const osHoled = await osUntil(osRoom, (view) => view.room?.state === 'enclosed' && view.room.area !== osWhole, 'the server takes the odd column out of the room');
check(
  Math.abs(Number.parseFloat(osWhole) - osArea(osHoled) - 0.12) < 0.011,
  `Anna ticks the odd column's Room Bounding: the room is ${osHoled.room.area}, its 0.12 m² section taken out of ${osWhole}`,
);
for (const page of [anna, ben]) await osTagIs(page, 'RB-1', osHoled.room.area);
pass('both browsers tag the room with the area less the odd column');

// Her undo gives the area back; her next takes the column away in both browsers.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'element.bounding');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await osTagIs(page, 'RB-1', osWhole);
pass("Anna's undo: the odd column bounds no room again, and both browsers tag the room's whole area");
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'column.place');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('OS-col'));
await osUntil(async () => (await osAsAnna('columns')).columns.some((c) => c.id === 'OS-col'), (found) => !found, 'the undo takes the odd column away');
pass("Anna's next undo takes the odd column away, in both browsers and on the server");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, the odd column's included, matches the server's`);
}
}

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

console.log('\n   Curved walls, with a door along the arc');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a curved wall in the clear strip west of the building, inside the plan as it is
// zoomed to fit, with the wall tool's Shape set to an arc through three points: from (-1500, 1500)
// to (-1500, 5500) mm through (-1900, 3500) mm, so round a centre at (3300, 3500) mm, 5200 mm
// away (a 4000 mm chord bowed 400 mm: (2000^2 + 400^2) / 800), clockwise. Ben's page has it, drawn
// by its facets round the arc; Anna puts a door in it with the door tool at its middle, and Ben
// sees the door standing in the wall, square to the arc there. Both browsers build the wall and the
// door as the server does. Both pages open Level 1's plan first: the section before this one
// leaves them on Level 2's.
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await roofHome(anna);
await roofHome(ben);
const arcKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-shape"]');
await anna.locator('#pv-side select[data-key="wall-shape"]').selectOption('three');
await anna.waitForSelector('#hint:has-text("Curved wall")');
await anna.locator('#pv-side select[data-key="wall-type"]').selectOption({ label: 'Concrete 200' });
for (const [x, y] of [[-1500, 1500], [-1500, 5500], [-1900, 3500]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
await shot(anna, 'anna-curved-wall-drawn');
const arcWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.arc' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(arcWallOf, arcKnown);
const arcWall = await ben.evaluate(arcWallOf, arcKnown);
await anna.keyboard.press('Escape');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.recipe?.args?.layers, arcWall);
const arcCircle = await ben.evaluate((id) => {
  const args = window.spare.elements.get(id).el.recipe.args;
  const mm = (text) => Number(String(text).split(':').pop()) / 6400;
  return { cx: mm(args.centre[0]), cy: mm(args.centre[1]), r: mm(args.radius), turn: args.turn };
}, arcWall);
check(
  Math.abs(arcCircle.cx - 3300) < 1 && Math.abs(arcCircle.cy - 3500) < 1 && Math.abs(arcCircle.r - 5200) < 1 && arcCircle.turn === 'right',
  `Anna's curved wall is round (${arcCircle.cx}, ${arcCircle.cy}) mm, ${arcCircle.r} mm away, clockwise, and is in Ben's browser`,
);
// What a page draws of `id`: its outline's corners, each its distance from the arc's centre.
const arcRadii = (page, id) =>
  page.evaluate(
    ([id, c]) => {
      const polygon = document.querySelector(`g.element[data-id="${id}"] polygon.body`);
      if (!polygon) return null;
      return polygon
        .getAttribute('points')
        .trim()
        .split(/\s+/)
        .map((p) => p.split(',').map(Number))
        .map(([x, y]) => Math.hypot(x - c.cx, y - c.cy));
    },
    [id, arcCircle],
  );
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`), arcWall);
const arcDrawn = await arcRadii(ben, arcWall);
check(
  // The type is 225 mm thick about the arc: its faces 112.5 mm either side.
  arcDrawn.length > 20 && arcDrawn.every((r) => r > 5200 - 114 && r < 5200 + 114),
  `Ben's plan draws the wall round its arc, ${arcDrawn.length} corners each between its faces' radii`,
);

// The door tool: the click is the middle of the door, at the arc's middle. The tool finds the wall
// under the click among what Anna's own page holds, so her page has the wall, filled and built,
// before she clicks: both pages are loading Level 1 again after the switch from Level 2, and hers,
// busy drawing, can have the wall later than Ben's does.
await anna.waitForFunction((id) => {
  const piece = window.spare.elements.get(id);
  return Boolean(piece?.shape?.names?.length && piece.fill?.recipe?.args?.layers);
}, arcWall);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForSelector('#hint:has-text("Door:")');
const arcDoorClick = await onPlan(anna, -1900, 3500);
await anna.mouse.click(arcDoorClick.x, arcDoorClick.y);
const arcDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
// Her own page has the door first; if it never comes, what her page said is why.
await anna.waitForFunction(arcDoorOn, arcWall).catch(async () => {
  throw new Error(`FAILED: Anna's door is not in her page; it said: ${await anna.locator('#toast-m').textContent()}`);
});
await ben.waitForFunction(arcDoorOn, arcWall);
const arcDoor = await ben.evaluate(arcDoorOn, arcWall);
await anna.keyboard.press('Escape');
const arcAlong = await ben.evaluate((id) => window.spare.elements.get(id).el.props['@host.along'], arcDoor);
// The arc's middle is 5200 x atan(2000 / 4800) = 2053 mm along it; the door's near jamb half its
// 900 mm before that.
const arcAlongMm = Number(String(arcAlong).split(':').pop()) / 6400;
check(Math.abs(arcAlongMm - (2053 - 450)) < 20, `Anna's door is in Ben's browser, ${arcAlongMm} mm along the arc`);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`), arcDoor);
  // The door is straight: square to the arc at its middle, its corners within the wall's faces
  // and the 20 mm its jambs stand off the arc (900^2 / 8 / 5200).
  const radii = await arcRadii(page, arcDoor);
  check(radii.every((r) => r > 5200 - 113 - 25 && r < 5200 + 113 + 25), `the door stands in the curved wall, every corner of it, in ${name}'s plan`);
}
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  for (const id of [arcWall, arcDoor]) {
    await until(
      async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await page.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
      ([server, here]) => Boolean(server) && server === here,
      `${name}'s page builds ${id} as the server does`,
    );
  }
}
pass("the curved wall's and its door's bodies are the server's in both browsers");
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length > 0) console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the curved wall's and its door's included, matches the server's`);
}
await shot(ben, 'ben-curved-wall');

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

console.log('\n   A wall dragged while the server answers slowly');
// Covers: app/core/late.js app/core/channel.js app/core/state.js app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
//   app/tools/architecture/room.js crates/construct-rooms/ crates/construct-spatial/
//   crates/construct-api/src/cloud/rooms.rs crates/construct-api/src/cloud/spaces.rs
//   crates/construct-regen/src/rooms.rs crates/construct-regen/src/room_plan.rs
// A drag is an entry for each move, and each entry has every element that reads records filled
// again by the server. On a busy computer each filling comes late; a page that asked for every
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

console.log('\n   Levels at one height, and grid names that differ by case');
// Covers: app/tools/project/levels.js crates/construct-levels/ crates/construct-api/src/cloud/levels.rs
//   crates/construct-regen/src/levels.rs app/tools/architecture/grid.js crates/construct-grids/
//   crates/construct-api/src/cloud/grids.rs crates/construct-regen/src/datum.rs app/core/undo.js
//   crates/construct-api/src/cloud/undo.rs
// Levels may share an elevation, and only one of them there is a building storey: Ben makes a level
// at Level 1's height and the later one is not a storey; asking for a second building storey there
// is refused in the server's words. Grids are named exactly: Ea and EA are two grids, and the
// second EA is refused. Each step is undone and redone, and Anna reads the server.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stacklevels"]').click();
await ben.waitForSelector(`${manager} [data-key="new-level-name"]`);
const atOne = (await asAnna('levels')).find((l) => l.id === '1');
await ben.locator(`${manager} [data-key="new-level-name"]`).fill('Datum at one');
await ben.locator(`${manager} [data-key="new-level-elevation"]`).fill(atOne.shown);
await ben.locator(`${manager} [data-key="new-level-make"]`).click();
const datumRow = () => asAnna('levels').then((all) => all.find((l) => l.name === 'Datum at one'));
const datum = await until(datumRow, (found) => found, 'the level at one height is listed');
check(datum.elevation === atOne.elevation, 'two levels stand at one height: the server lists both');
check(datum.storey === false && (await asAnna('levels')).find((l) => l.id === '1').storey === true, 'the later level is not a building storey and Level 1 still is');
check(
  (await ben.locator(`${manager} [data-key="level-storey:${datum.id}"]`).isChecked()) === false,
  "Ben's dialog shows the later level without its building storey box ticked",
);
await ben.locator(`${manager} [data-key="level-storey:${datum.id}"]`).check();
await ben.waitForSelector(`${manager} [data-problem="level:${datum.id}"]`);
const storeyWords = await ben.locator(`${manager} [data-problem="level:${datum.id}"]`).textContent();
check(
  /building storey at .* is already the building storey at that elevation/.test(storeyWords),
  `a second building storey at one height is refused in the server's words: ${storeyWords}`,
);
check((await datumRow()).storey === false, 'and the server still holds the level as no storey');
await closeDialog();
await undoRedo('A level at an existing height', datumRow, (found) => found === undefined, (found) => found?.storey === false);

const gridNames = () => anna.evaluate(() => [...(window.spare.datums.get(window.spare.model.id)?.values() ?? [])]
  .filter((piece) => piece.el.kind === 'grid').map((piece) => piece.el.name).sort());
await ben.evaluate(() => {
  window.spare.edit('grid.create', { grid: 'G-ea', name: 'Ea', x0: '20000', y0: '0', x1: '20000', y1: '5000' });
  window.spare.edit('grid.create', { grid: 'G-EA', name: 'EA', x0: '21000', y0: '0', x1: '21000', y1: '5000' });
});
await until(gridNames, (names) => names.includes('Ea') && names.includes('EA'), 'grids Ea and EA are both made');
pass('grids named Ea and EA are two grids, in both browsers');
await ben.evaluate(() => window.spare.edit('grid.create', { grid: 'G-EA2', name: 'EA', x0: '22000', y0: '0', x1: '22000', y1: '5000' }));
await ben.waitForFunction(() => /Another grid is already named/.test(document.getElementById('toast-m').textContent));
check((await gridNames()).filter((name) => name === 'EA').length === 1, 'a second grid named exactly EA is refused and changes nothing');
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'grid.create');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await until(gridNames, (names) => !names.includes('EA') && names.includes('Ea'), 'the undo takes grid EA away');
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
await until(gridNames, (names) => names.includes('EA') && names.includes('Ea'), 'the redo puts grid EA back');
pass('undo and redo of grid EA leave Ea alone');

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

console.log('\n   Fill patterns, drafting and model');
// Covers: app/tools/project/fills.js app/tools/annotate/region.js server/src/fills.rs
//   app/tools/annotate/detail.js app/tools/annotate/detail-component.js app/tools/annotate/line.js
//   crates/construct-detailing/ crates/construct-api/src/cloud/detailing.rs app/tools/project/graphics.js
//   app/tools/project/views.js crates/construct-views/ crates/construct-api/src/cloud/views.rs
//   server/src/plan.rs crates/construct-drawing/ crates/construct-styles/
// The project's table of fill patterns, in a dialog and in the tools that name one. Anna opens Manage,
// Fill patterns: the dialog lists the server's table, drafting and model patterns apart, each with
// the swatch the server drew; Ben's page lists the same. The Filled Region tool offers the drafting
// patterns only (the standard set's solid fill, diagonal hatches and crosshatch among them, never a
// model pattern such as brick courses); Anna draws a region in crosshatch and changes it to the solid
// fill, and Ben and the server hold each. A model pattern for a region is refused in the server's
// words and changes nothing, and so is one for a cut in a view's graphics rules, whose controls
// offer the drafting patterns too. On a server with the geometry kernel both browsers draw the
// crosshatch as lines and the solid fill as a filled shape.
const fpKernel = process.env.STACK_GEOMETRY === 'kernel';
const fpLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
for (const page of [anna, ben]) {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
}
await anna.click(fpLeaf('Level 1 plan'));
await ben.click(fpLeaf('Level 1 plan'));
const fpViews = await asAnna('views');
const fpView = fpViews.find((v) => v.name === 'Level 1 plan').id;
await anna.waitForFunction((view) => window.spare.openView === view && window.spare.detail?.listing, fpView);
await ben.waitForFunction((view) => window.spare.openView === view && window.spare.detail?.listing, fpView);

// The table, from the server.
const fpTable = await asAnna('fill-patterns');
const fpDrafting = fpTable.filter((p) => p.kind === 'drafting').map((p) => p.name).sort();
const fpModel = fpTable.filter((p) => p.kind === 'model').map((p) => p.name);
check(
  ['solid', 'diagonal', 'crosshatch', 'concrete', 'earth', 'insulation'].every((name) => fpDrafting.includes(name)),
  `the server's drafting patterns hold the solid fill, the hatches, concrete, earth and insulation (${fpDrafting.length} in all)`,
);
check(
  ['brick running', 'block running', 'tile 300', 'tile 600'].every((name) => fpModel.includes(name)),
  `and its model patterns hold the brick and block courses and the tiles (${fpModel.length} in all)`,
);
check(
  fpTable.every((p) => p.swatch.startsWith('<svg') && p.swatch.includes('data-role=')),
  'every pattern comes with a swatch the server drew, with something in it',
);

// The dialog, in both browsers.
for (const page of [anna, ben]) {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackfills"]').click();
  await page.waitForSelector(`${manager} [data-fill-table="model"] [data-fill="brick running"]`);
  const rows = await page.evaluate(() =>
    [...document.querySelectorAll('#stack-manage tr[data-fill]')].map((row) => ({
      name: row.dataset.fill,
      kind: row.dataset.fillKind,
      swatch: Boolean(row.querySelector('[data-fill-swatch] svg')),
    })),
  );
  check(
    rows.length === fpTable.length && rows.every((row) => fpTable.some((p) => p.name === row.name && p.kind === row.kind) && row.swatch),
    `the Fill patterns dialog lists the server's ${fpTable.length} patterns, each in its own kind's table with its swatch`,
  );
  check(
    (await page.locator(`${manager} [data-fill-table="drafting"] [data-fill="brick running"]`).count()) === 0 &&
      (await page.locator(`${manager} [data-fill-table="model"] [data-fill="concrete"]`).count()) === 0,
    'a drafting pattern is not in the model table, nor a model pattern in the drafting one',
  );
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
}

// The Filled Region tool offers the drafting patterns.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:detail-region"]').first().click();
await anna.waitForFunction(() => S.tool === 'detail-region');
const fpSelect = '#pv-side select[data-key="detail-region-pattern"]';
await anna.waitForFunction((sel) => document.querySelector(`${sel} option`), fpSelect);
const fpOffered = await anna.locator(`${fpSelect} option`).evaluateAll((options) => options.map((o) => o.value));
check(
  JSON.stringify([...fpOffered].sort()) === JSON.stringify(fpDrafting),
  `the tool offers exactly the server's drafting patterns: ${fpOffered.length} of them, no brick course or tile`,
);
await anna.locator(fpSelect).selectOption('crosshatch');
for (const [x, y] of [[12000, 9000], [14000, 9000], [14000, 10000], [12000, 10000]]) await clickModel(anna, x, y);
await anna.waitForSelector('#pv-side [data-detail-corners]:has-text("4 picked")');
await anna.keyboard.press('Enter');
const fpDetail = () => asAnna(`views/${fpView}/detail`);
const fpRegion = await until(
  async () => (await fpDetail()).regions.find((r) => r.pattern === 'crosshatch'),
  (found) => found,
  'the server lists the crosshatch region',
);
await ben.waitForFunction(
  (id) => window.spare.detail?.listing?.regions?.some((r) => r.id === id && r.pattern === 'crosshatch'),
  fpRegion.id,
);
pass(`Anna draws region ${fpRegion.id} in crosshatch: the server lists it and Ben's page holds it`);
if (fpKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`#pv-canvas g.drawn path[data-element="${fpRegion.id}"][data-role="pattern"]`, { state: 'attached' });
  }
  pass('both browsers draw the crosshatch as pattern lines');
}

// She picks it by its edge and changes it to the solid fill.
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.waitForSelector(`#pv-canvas g.dtl.own[data-detail="${fpRegion.id}"]`, { state: 'attached' });
const fpAt = await onPlan(anna, 13000, 9000);
await anna.mouse.click(fpAt.x, fpAt.y);
await anna.waitForFunction((want) => S.sel === want, fpRegion.id);
await anna.locator('#pv-side select[data-key="detail-region-own-pattern"]').selectOption('solid');
await ben.waitForFunction(
  (id) => window.spare.detail?.listing?.regions?.some((r) => r.id === id && r.pattern === 'solid'),
  fpRegion.id,
);
check(
  (await fpDetail()).regions.find((r) => r.id === fpRegion.id).pattern === 'solid',
  "the region is the solid fill: Ben's page and the server hold it",
);
if (fpKernel) {
  for (const page of [anna, ben]) {
    await page.waitForSelector(`#pv-canvas g.drawn path[data-element="${fpRegion.id}"][data-role="fill"]`, { state: 'attached' });
    await page.waitForSelector(`#pv-canvas g.drawn path[data-element="${fpRegion.id}"][data-role="pattern"]`, { state: 'detached' });
  }
  pass('both browsers draw it as a filled shape, and its pattern lines are gone');
}

// A model pattern is not a region's: refused in the server's words, the region as it was.
await anna.evaluate(
  (id) => window.spare.edit('detail.region.fill', { region: id, pattern: 'brick running', colour: '#000000' }),
  fpRegion.id,
);
await anna.waitForFunction(() => /is a model pattern: a region takes a drafting one/.test(document.getElementById('toast-m').textContent));
check(
  (await fpDetail()).regions.find((r) => r.id === fpRegion.id).pattern === 'solid',
  "a brick pattern for the region is refused in the server's words and the region is still solid",
);

// And not a cut's, in a view's graphics rules, whose controls offer the drafting patterns.
await anna.click('#browser [data-act="stackviewgraphics"]');
await anna.waitForSelector('#stack-manage [data-key="gfx-category"]');
await anna.locator('#stack-manage [data-key="gfx-category"]').selectOption('100');
await anna.waitForSelector('#stack-manage [data-key="gfx-fill"]');
const fpGfx = await anna.locator('#stack-manage [data-key="gfx-fill"] option').evaluateAll((options) => options.map((o) => o.value).filter((v) => v));
check(
  JSON.stringify([...fpGfx].sort()) === JSON.stringify(fpDrafting),
  'the graphics rules offer a cut the same drafting patterns, the solid fill among them',
);
await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await anna.waitForSelector('#dlg', { state: 'hidden' });
await anna.evaluate(
  (view) => window.spare.edit('view.graphics.set', { view, category: 100, edge: 'cut', style: { fill: { pattern: 'brick running', colour: [0, 0, 0] } } }),
  fpView,
);
await anna.waitForFunction(() => /is a model pattern: a cut takes a drafting one/.test(document.getElementById('toast-m').textContent));
const fpRules = await asAnna(`views/${fpView}/graphics`);
check(
  !fpRules.rules.some((r) => r.category === 100 && r.cut?.fill),
  "a brick pattern for the walls' cut is refused in the server's words and no rule is made",
);

// The region goes, and both pages let it go.
await anna.evaluate((id) => window.spare.edit('detail.region.delete', { region: id }), fpRegion.id);
await ben.waitForFunction((id) => !window.spare.detail?.listing?.regions?.some((r) => r.id === id), fpRegion.id);
pass("Anna deletes the region and Ben's page lets it go");

console.log('\n   The whole model in 3D');
// Covers: app/core/view3d/ app/core/viewport3d.js app/view3d.js server/src/scene_cells.rs
//   server/src/scene_display.rs server/src/scene_displays.rs server/src/scene_occupied.rs
//   app/tools/project/levels.js crates/construct-levels/ crates/construct-api/src/cloud/levels.rs
//   crates/construct-regen/src/levels.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// The 3D view draws every level of the model, wherever it stands, not only the plan's level inside the
// plan's box (piece A118, core/view3d/feeders/model.js): the server's rows by cell and its displays by hash,
// each element at its level's height, fitted to the model, kept right from the log. A page that has never
// opened 3D opens it here, so the whole model comes as it does for a person; the plan's level stays the
// level feeder's (built here, ahead of the log) and an element changes hands without moving.
{
const wm = await signIn('anna');
const wmErrors = [];
wm.on('console', (message) => {
  if (message.type() === 'error' && /3D view/.test(message.text())) wmErrors.push(message.text());
});
const wmBase = await wm.evaluate(() => `/api/projects/${window.spare.project}/models/${window.spare.model.id}`);
const wmJson = (path) => wm.evaluate((url) => fetch(url).then((r) => r.json()), `${wmBase}/${path}`);
const wmStats = () => wm.evaluate(() => window.spare.three.stats());
const wmMine = () => wm.evaluate(() => window.spare.three?.stats().feeders.model ?? null);
const wmSettled = () =>
  wm.waitForFunction(() => {
    const model = window.spare.three?.stats().feeders.model;
    return model?.settled && model.elements > 0;
  }, null, { timeout: 90000 });
// Where element `id` is in the view: the lowest point of its box in the view's axes (y up, in mm), worked
// out from the batch, the item's matrix and the group's offset; null when the view does not hold it.
const wmWhere = (id) =>
  wm.evaluate(async (element) => {
    const THREE = await import('three');
    const { store } = window.spare.three;
    const slot = store.slots(element)[0];
    if (!slot) return null;
    const box = new THREE.Box3();
    slot.mesh.getBoundingBoxAt(slot.geometry, box);
    const matrix = new THREE.Matrix4();
    slot.mesh.getMatrixAt(slot.instance, matrix);
    box.applyMatrix4(matrix);
    const at = store.group.position;
    return { x: box.min.x + at.x, y: box.min.y + at.y, z: box.min.z + at.z };
  }, id);
const wmOwner = (id) => wm.evaluate((element) => window.spare.three.store.ownerOf(element), id);
// What the canvas shows that is not its background, as a box in pixels, once the view has stopped drawing.
const wmShown = async () => {
  let frames = (await wmStats()).frames;
  for (let tries = 0; tries < 50; tries += 1) {
    await wm.waitForTimeout(300);
    const now = (await wmStats()).frames;
    if (now === frames) break;
    frames = now;
  }
  await wm.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await wm.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return wm.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(0, 0, flat.width, flat.height);
    const edge = 4;
    const ref = (edge * flat.width + edge) * 4;
    const apart = (i) => Math.abs(pixels[i] - pixels[ref]) + Math.abs(pixels[i + 1] - pixels[ref + 1]) + Math.abs(pixels[i + 2] - pixels[ref + 2]) > 24;
    const found = { left: flat.width, right: -1, top: flat.height, bottom: -1, width: flat.width, height: flat.height };
    for (let y = edge; y < flat.height - edge; y += 1) {
      for (let x = edge; x < flat.width - edge; x += 1) {
        if (!apart((y * flat.width + x) * 4)) continue;
        found.left = Math.min(found.left, x);
        found.right = Math.max(found.right, x);
        found.top = Math.min(found.top, y);
        found.bottom = Math.max(found.bottom, y);
      }
    }
    return found;
  }, png);
};
const wmFramed = (shown) =>
  shown.right >= 0 && shown.left >= 8 && shown.top >= 8 && shown.right <= shown.width - 8 && shown.bottom <= shown.height - 8 &&
  Math.max((shown.right - shown.left) / shown.width, (shown.bottom - shown.top) / shown.height) >= 0.3;
const wmLevels = Object.fromEntries((await wmJson('levels')).map((level) => [level.id, Number(level.elevation.split(':').pop()) / 6400]));

// The whole model opens, from the first frame the view is shown.
await wm.click('#browser [data-act="go"][data-a="3d"]');
await wm.waitForSelector('#iso-canvas canvas');
await wmSettled();
const wmOpened = await wmMine();
check(wmOpened.failed === 0 && !wmOpened.error, `the 3D view opens the whole model: ${wmOpened.cells} cells in ${wmOpened.groups} groups, ${wmOpened.elements_listed} elements listed, ${wmOpened.displays_fetched} displays fetched in ${wmOpened.requests} requests, nothing failed`);
check(wmOpened.first_piece !== null && wmOpened.done !== null && wmOpened.first_piece <= wmOpened.done, `its first element was in ${Math.round(wmOpened.first_piece)} ms and the last in ${Math.round(wmOpened.done)} ms`);
check(wmOpened.displays_fetched <= wmOpened.elements_listed, 'and a display that elements share is fetched once');
// Everything the server lists is drawn, except what is not drawn in 3D: a room, a grid or reference plane, a
// workshop part, and what has no triangles.
const wmListed = await wm.evaluate(async (base) => {
  const { cells } = await (await fetch(`${base}/cells/occupied`)).json();
  const listed = [];
  for (let at = 0; at < cells.length; at += 256) {
    const group = cells.slice(at, at + 256).map(([x, y]) => `${x}:${y}`).join(',');
    listed.push(...(await (await fetch(`${base}/cells?cells=${group}`)).json()).elements);
  }
  return listed;
}, wmBase);
const wmAbsent = await wm.evaluate(async ({ listed, base }) => {
  const { late } = await import('/core/late.js');
  const { store } = window.spare.three;
  const absent = [];
  for (const element of listed) {
    if (store.has(element.id) || late.isRoom(element) || late.isDatum(element) || late.isWorkshop(element)) continue;
    const display = await (await fetch(`${base}/displays/${element.displays[0].id}`)).json();
    if (display.mesh?.indices?.length > 0) absent.push(`${element.id} (${element.kind})`);
  }
  return absent;
}, { listed: wmListed, base: wmBase });
check(wmListed.length >= 20 && wmAbsent.length === 0, `every one of the ${wmListed.length} elements the server lists is drawn, bar those that are not drawn in 3D${wmAbsent.length ? `; missing: ${wmAbsent.slice(0, 8).join(', ')}` : ''}`);
check(new Set(wmListed.map((element) => element.level)).size >= 2, 'on two levels or more');
check(wmErrors.length === 0, `and the view reported nothing wrong (${wmErrors.join('; ')})`);

// Each at its level's height; the plan's level is the level feeder's and the rest the model feeder's, and a
// level that is left changes hands without a wall moving.
const wmLow = (await wmWhere('W-101'))?.y;
const wmHigh = (await wmWhere('W-201'))?.y;
check(Math.abs(wmLow - wmLevels['1']) < 1 && Math.abs(wmHigh - wmLevels['2']) < 1 && wmHigh > wmLow, `W-101 stands at Level 1's height, ${wmLow} mm, and W-201 at Level 2's, ${wmHigh} mm`);
const wmHeld = [await wmOwner('W-101'), await wmOwner('W-201')];
check(wmHeld[0] === 'level' && wmHeld[1] === 'model', `with the plan on Level 1, its wall W-101 is held by the level (${wmHeld[0]}) and the wall above it, W-201, by the model (${wmHeld[1]})`);
const wmBefore = [await wmWhere('W-101'), await wmWhere('W-201')];
await wm.click('#browser [data-act="view"][data-a="l2"]');
await wm.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
await wm.click('#browser [data-act="go"][data-a="3d"]');
await wm.waitForFunction(() => window.spare.three.store.ownerOf('W-201') === 'level' && window.spare.three.store.ownerOf('W-101') === 'model');
const wmAfter = [await wmWhere('W-101'), await wmWhere('W-201')];
check(JSON.stringify(wmBefore) === JSON.stringify(wmAfter), 'with the plan on Level 2 the two have changed hands, and neither has moved');

// The view is fitted to the model: all of it in view, none cut off at an edge. Turned by the person it stays
// theirs; the button puts it back.
const wmFirst = await wmShown();
check(wmFramed(wmFirst), `the view is fitted to the whole model: it spans x ${wmFirst.left} to ${wmFirst.right} of ${wmFirst.width}, y ${wmFirst.top} to ${wmFirst.bottom} of ${wmFirst.height}, clear of the edges`);
await wm.locator('#iso-canvas canvas').hover();
await wm.mouse.wheel(0, -600);
const wmZoomed = await wmShown();
check(wmZoomed.right - wmZoomed.left > wmFirst.right - wmFirst.left + 40, 'a person who zooms in is not fitted again by what arrives');
await wm.click('#iso-fit');
const wmFitted = await wmShown();
check(wmFramed(wmFitted) && Math.abs(wmFitted.left - wmFirst.left) <= 12 && Math.abs(wmFitted.right - wmFirst.right) <= 12 && Math.abs(wmFitted.top - wmFirst.top) <= 12 && Math.abs(wmFitted.bottom - wmFirst.bottom) <= 12, '"Fit the model" puts it back as it was fitted');

// Another person's changes, on a level the plan does not show, arrive from the server's builds.
const wmCount = (await wmMine()).elements;
await ben.evaluate(() => window.spare.edit('wall.draw', { element: 'WM-1', type: 'wall-concrete-200', level: '2', start: ['41000', '41000'], end: ['45000', '41000'], height: '2700 mm' }));
await wm.waitForFunction(() => window.spare.three.store.has('WM-1') && window.spare.three.stats().feeders.model.settled, null, { timeout: 30000 });
const wmNew = await wmWhere('WM-1');
check(Math.abs(wmNew.y - wmLevels['2']) < 1 && Math.abs(wmNew.x - 41000) < 150, `Ben draws a wall on Level 2 at 41 m, and it is in Anna's 3D view at Level 2's height, ${wmNew.y} mm`);
check((await wmMine()).elements === wmCount + 1, 'the model feeder holds one element more');
await ben.evaluate(() => window.spare.edit('element.delete', { element: 'WM-1' }));
await wm.waitForFunction(() => !window.spare.three.store.has('WM-1'), null, { timeout: 30000 });
check((await wmMine()).elements === wmCount, 'Ben deletes it, and it leaves the view and the model feeder');

// A level moved moves what stands on it.
await ben.evaluate(() => {
  window.spare.edit('level.create', { level: 'WM-L', name: 'Mezzanine', elevation: '9000 mm' });
  window.spare.edit('wall.draw', { element: 'WM-2', type: 'wall-concrete-200', level: 'WM-L', start: ['41000', '45000'], end: ['45000', '45000'], height: '2700 mm' });
});
await wm.waitForFunction(() => window.spare.three.store.has('WM-2'), null, { timeout: 30000 });
check(Math.abs((await wmWhere('WM-2')).y - 9000) < 1, 'a wall on a new level stands at its height, 9000 mm');
await ben.evaluate(() => window.spare.edit('level.elevation', { level: 'WM-L', elevation: '9500 mm' }));
await wm.waitForFunction(async () => {
  const slot = window.spare.three.store.slots('WM-2')[0];
  const THREE = await import('three');
  const box = new THREE.Box3();
  slot.mesh.getBoundingBoxAt(slot.geometry, box);
  const matrix = new THREE.Matrix4();
  slot.mesh.getMatrixAt(slot.instance, matrix);
  box.applyMatrix4(matrix);
  return Math.abs(box.min.y + window.spare.three.store.group.position.y - 9500) < 1;
}, null, { timeout: 30000 });
pass('Ben moves that level to 9500 mm, and the wall on it follows');

// A model wider than the view used to see (500 m) is fitted whole and not cut off at its far end.
await ben.evaluate(() => window.spare.edit('wall.draw', { element: 'WM-FAR', type: 'wall-concrete-200', level: '2', start: ['600000', '0'], end: ['604000', '0'], height: '2700 mm' }));
await wm.waitForFunction(() => window.spare.three.store.has('WM-FAR'), null, { timeout: 30000 });
await wm.click('#iso-fit');
const wmWide = await wmShown();
const wmReach = await wm.evaluate(() => ({ far: window.spare.three.camera.far, near: window.spare.three.camera.near }));
check(wmFramed(wmWide) && (wmWide.right - wmWide.left) / wmWide.width > 0.5 && wmReach.far > 600000, `a model 600 m wide is fitted whole, its far wall in view (the far plane is ${Math.round(wmReach.far / 1000)} m, the near ${Math.round(wmReach.near / 1000)} m, it spans x ${wmWide.left} to ${wmWide.right} of ${wmWide.width})`);

await ben.evaluate(() => {
  window.spare.edit('element.delete', { element: 'WM-FAR' });
  window.spare.edit('element.delete', { element: 'WM-2' });
  window.spare.edit('level.delete', { level: 'WM-L' });
});
await wm.waitForFunction(() => !window.spare.three.store.has('WM-FAR') && !window.spare.three.store.has('WM-2'), null, { timeout: 30000 });
// The keeper's own checks, in the page against its own server.
const wmChecks = await wm.evaluate(
  `(async () => { const { createWhole, cellGroups, paced } = await import('/core/view3d/whole.js'); return (${wholeChecks.toString()})(createWhole, cellGroups, paced); })()`,
);
check(wmChecks.length > 25, `the whole model's own checks ran in the page (${wmChecks.length} of them)`);
for (const { ok, label } of wmChecks) check(ok, `the whole model: ${label}`);
check(wmErrors.length === 0, 'and nothing went wrong in the 3D view meanwhile');
await wm.context().close();
}

console.log('\n   Ceilings, shape-edited');
// Covers: app/tools/architecture/ceiling.js app/tools/architecture/ceiling-shape.js app/tools/architecture/slab-shape.js crates/construct-slabs/ crates/construct-api/src/cloud/ceilings.rs crates/construct-api/src/cloud/ceilings/
// Anna sketches a plain ceiling, 3 m by 1.8 m, of the first ceiling type, 2700 mm over its level, picks
// it, and puts a point 100 mm up in the middle: a dome. Both plans draw the point with its height and the
// creases the server's triangles make (four falls, so eight lines), and both browsers hold the body as it
// was built: every layer follows the top, the 13 mm plaster measured square to its falls, so the box goes
// out to 14 mm under the corners and up to 100 mm at the dome; the server's rows give the exposed face's
// highest point. She raises one edge by the row of its own in the palette (the point on each end of it is
// made), draws a split line and sets its height in its row, and a point put off the ceiling is turned
// back in the server's words. She lets go; only then does Ben pick the ceiling and lower a point of his
// own, and both records hold both people's points. Her reset takes the shape off and her undo puts it
// back, each seen in both browsers; she deletes the ceiling so the plan ends as it began.
{
  // The plan of Level 1, where the seed building's wall W-101 stands (an earlier section deletes its door D-101); the section before this one left Level 2's open.
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.click('#b-disc');
    await page.click('#disc-menu [data-a="architecture"]');
    await page.waitForSelector('#browser [data-act="view"][data-a="l1"]');
    await page.click('#browser [data-act="view"][data-a="l1"]');
    try {
      await page.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(() => ({
        elements: [...document.querySelectorAll('#pv-canvas g.element')].map((g) => g.dataset.id).slice(0, 12),
        browser: document.querySelector('#browser')?.innerText.slice(0, 200),
        side: document.querySelector('#pv-side')?.innerText.slice(0, 120),
      }));
      console.log(`      ${who}'s page shows no wall W-101 on Level 1: ${JSON.stringify(seen)}`);
      throw error;
    }
  }
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  // The detail section's floor F-dt, with its slope, is left standing where this section draws: Anna
  // deletes it first, so nothing of hers is under the ceiling.
  if (await anna.evaluate(() => window.spare.elements.has('F-dt'))) {
    await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-dt' }));
    for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('F-dt'));
    await anna.waitForFunction(() => window.spare.pending.length === 0);
    await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  }
  // What stands on Level 1 now, which Ben's page holds only once it shows that plan.
  const csKnown = await ben.evaluate(() => [...window.spare.elements.keys()]);
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:ceiling"]');
  await anna.waitForSelector('#pv-side select[data-key="ceiling-mode"]');
  await anna.locator('#pv-side select[data-key="ceiling-mode"]').selectOption('sketch');
  await anna.waitForSelector('#pv-side [data-ceiling-sketch="empty"]');
  const csCorners = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
  await floorClicks(anna, [...csCorners, csCorners[0]]);
  await anna.waitForSelector('#pv-side [data-ceiling-sketch="closed"]');
  await anna.keyboard.press('Enter');
  const csOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'ceiling' && !known.includes(p.el.id))?.el.id;
  await ben.waitForFunction(csOf, csKnown);
  const csId = await ben.evaluate(csOf, csKnown);
  check(Boolean(csId), 'Anna sketches a plain ceiling, 3 m by 1.8 m, and Ben has it');
  await anna.keyboard.press('Escape');

  // A page draws a ceiling once it has fetched it: wait for its plan to show it, then click its edge,
  // which is what picks it (its fill takes no click).
  const csPick = async (page, x, y) => {
    await page.waitForSelector(`g.element[data-id="${csId}"] path.ceiling`, { state: 'attached' });
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
    try {
      await page.waitForSelector('#pv-side [data-ceiling-top-part]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(
        ([px, py]) => {
          const hit = document.elementFromPoint(px, py);
          return {
            under: hit ? `${hit.tagName}.${hit.getAttribute('class') ?? ''} in ${hit.closest('[data-id]')?.dataset.id ?? 'nothing'}` : 'nothing',
            side: document.querySelector('#pv-side')?.innerText.slice(0, 300),
          };
        },
        [at.x, at.y],
      );
      console.log(`      pick of ${csId} at ${at.x},${at.y} found no shape part: ${JSON.stringify(seen)}`);
      throw error;
    }
    await page.waitForFunction((who) => window.spare.claims.get(who)?.person === window.spare.me.person.id, csId);
  };
  const csLetGo = async (page) => {
    await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
    await ben.waitForFunction((who) => !window.spare.claims.has(who), csId);
    await anna.waitForFunction((who) => !window.spare.claims.has(who), csId);
  };
  const csRead = (id) => ben.evaluate((url) => fetch(url).then((r) => r.json()), `${model}/parameters/${id}`);
  const csShown = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
  const csPoints = (id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.map((p) => p.id).join(',');
  const csBody = ([id, low, high]) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === low && window.spare.elements.get(id).shape.bounds.max[2] === high;
  const csPoint = (id, point) => `[data-ceiling-top="${id}"] [data-ceiling-top-point="${point}"]`;

  await csPick(anna, 7000, -1400);
  check((await anna.locator('#pv-side [data-ceiling-top-now]').textContent()) === 'Plain', "Anna's palette says the ceiling's top is plain");
  await anna.locator('#pv-side input[data-key="ceiling-top-height"]').fill('100 mm');
  await anna.locator('#pv-side input[data-key="ceiling-top-height"]').press('Enter');
  await anna.click('#pv-side [data-key="ceiling-top-point"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csDome = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(csDome.x, csDome.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(csPoint(csId, 'p0'), { state: 'attached' });
    await page.waitForFunction(csBody, [csId, -14, 100]);
    await page.waitForFunction((id) => document.querySelectorAll(`[data-ceiling-top="${id}"] line.ceiling-top-crease`).length === 8, csId);
    const label = await page.locator(`${csPoint(csId, 'p0')} text`).textContent();
    check(label === '100 mm', `${who}'s plan draws the dome with its height, ${label}, and its four falls, and holds the body 14 mm under its corners and 100 mm up at the dome`);
  }
  pass("Anna's dome raises the ceiling's top, and Ben sees the new top");
  const csDomeRows = await until(
    () => csRead(csId),
    (view) => csShown(view, 'ceiling.highest') !== undefined,
    'the server works out the edited ceiling',
  );
  check(
    csShown(csDomeRows, 'ceiling.highest') === '100 mm' && csShown(csDomeRows, 'ceiling.area') === '5.40 m²',
    `the server gives the dome's highest point, ${csShown(csDomeRows, 'ceiling.highest')}, and its area, ${csShown(csDomeRows, 'ceiling.area')}`,
  );
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="ceiling.highest"]')?.textContent === '100 mm');
  check(
    (await anna.locator('#pv-side [data-ceiling-top-now]').textContent()) === '1 point, 0 split lines',
    "Anna's palette lists the point, read from the record",
  );
  await shot(ben, 'ben-ceiling-dome');

  // An edge raised by its own row: every point on it, and a point at each end of it.
  const csEdge = anna.locator('#pv-side input[data-key^="ceiling-top-edge-"]').first();
  await csEdge.fill('60 mm');
  await csEdge.press('Enter');
  for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 3, csId);
  check(
    (await ben.evaluate(csPoints, csId)) === 'p0,p1,p2' &&
      (await ben.evaluate((id) => window.spare.elements.get(id).el.recipe.args.top.points.filter((p) => p.height === `length:q0:${60 * 6400}`).length, csId)) === 2,
    "Anna raises one edge 60 mm in its row: both browsers' records hold a point at each end of it, 60 mm up",
  );
  for (const page of [anna, ben]) await page.waitForFunction(csBody, [csId, -14, 100]);

  // A split line by two clicks, on the two long sides, and its height in its row: both its ends.
  await anna.click('#pv-side [data-key="ceiling-top-split"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="split"]');
  const csFrom = await onPlan(anna, 7000, -1000);
  await anna.mouse.click(csFrom.x, csFrom.y);
  await anna.waitForSelector('#pv-side [data-ceiling-pick="split-end"]');
  const csTo = await onPlan(anna, 10000, -1000);
  await anna.mouse.click(csTo.x, csTo.y);
  for (const page of [anna, ben]) await page.waitForSelector(`[data-ceiling-top="${csId}"] [data-ceiling-top-split="s0"]`, { state: 'attached' });
  const csLine = anna.locator('#pv-side input[data-key="ceiling-top-line-s0"]');
  await csLine.fill('50 mm');
  await csLine.press('Enter');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.filter((p) => p.height === `length:q0:${50 * 6400}`).length === 2, csId);
  }
  pass("Anna draws a split line and sets its height in its row: both ends are 50 mm, in both browsers");

  // A point off the ceiling: turned back in the server's words, nothing changed.
  await anna.click('#pv-side [data-key="ceiling-top-point"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csOff = await onPlan(anna, 12000, -1400);
  await anna.mouse.click(csOff.x, csOff.y);
  await anna.waitForSelector('#pv-side [data-problem="ceiling-top"]');
  const csRefusal = await anna.locator('#pv-side [data-problem="ceiling-top"]').textContent();
  check(
    csRefusal === `${csId}'s shape: point p5 is not on the ceiling: it is outside it or in a hole`,
    `a point off the ceiling is turned back in the server's words: ${csRefusal}`,
  );

  // Anna lets go; Ben picks the ceiling and puts a point of his own, 30 mm down.
  await csLetGo(anna);
  await csPick(ben, 7000, -1400);
  await ben.locator('#pv-side input[data-key="ceiling-top-height"]').fill('-30 mm');
  await ben.locator('#pv-side input[data-key="ceiling-top-height"]').press('Enter');
  await ben.click('#pv-side [data-key="ceiling-top-point"]');
  await ben.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csBen = await onPlan(ben, 9500, -700);
  await ben.mouse.click(csBen.x, csBen.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(csPoint(csId, 'p5'), { state: 'attached' });
    const label = await page.locator(`${csPoint(csId, 'p5')} text`).textContent();
    check(label === '-30 mm', `${who}'s plan draws Ben's point with its height, ${label}`);
  }
  check(
    (await anna.evaluate(csPoints, csId)) === 'p0,p1,p2,p3,p4,p5',
    "both people's points are in the ceiling: Anna's dome, edge and line, and Ben's point",
  );
  pass("Ben's point lands on top of Anna's edits once she has let go, and she sees it");
  await csLetGo(ben);

  // Reset shape, and its undo.
  await csPick(anna, 7000, -1400);
  await anna.click('#pv-side [data-key="ceiling-top-reset"]');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => !document.querySelector(`[data-ceiling-top="${id}"]`) && !window.spare.elements.get(id)?.el.recipe.args.top, csId);
    await page.waitForFunction(csBody, [csId, -13, 0]);
  }
  pass("Anna's reset takes the shape off, and both browsers hold the plain ceiling's body, 13 mm deep");
  await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'ceiling.shape.reset');
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  for (const page of [anna, ben]) await page.waitForSelector(csPoint(csId, 'p0'), { state: 'attached' });
  pass('and her undo puts the shape back, in both browsers');
  await ben.waitForTimeout(1500);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const mismatched = await page.evaluate(() => window.spare.mismatches);
    if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
    check(mismatched.length === 0, `every body ${name}'s page built, the shape-edited ceiling included, matches the server's`);
  }

  // The ceiling deleted: the plan ends as it began.
  await csLetGo(anna);
  await csPick(anna, 7000, -1400);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), csId);
  pass('Anna deletes her ceiling, and it is gone from both plans');

  // A hole's edges are listed with the outline's and raised the same way: a second ceiling with an
  // opening has eight rows, and the last (an edge of the opening) puts a point at each end of it.
  await anna.evaluate(() => {
    const at = (x, y) => ({ at: [`${x}`, `${y}`] });
    window.spare.edit('ceiling.create', {
      element: 'CH-1',
      type: 'ceiling-plaster-13',
      level: window.spare.level,
      offset: '2700 mm',
      boundary: {
        outer: [at(7000, -2300), at(10000, -2300), at(10000, -500), at(7000, -500)],
        holes: [[at(7500, -2000), at(8000, -2000), at(8000, -1600), at(7500, -1600)]],
      },
    });
  });
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('CH-1'));
  await ben.waitForFunction(() => window.spare.elements.has('CH-1'));
  for (const page of [anna, ben]) await page.waitForSelector('g.element[data-id="CH-1"] path.ceiling', { state: 'attached' });
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const chAt = await onPlan(anna, 7000, -1400);
  await anna.mouse.click(chAt.x, chAt.y);
  await anna.waitForSelector('#pv-side [data-ceiling-top-part]');
  await anna.waitForFunction(() => document.querySelectorAll('#pv-side input[data-key^="ceiling-top-edge-"]').length === 8);
  const chHole = anna.locator('#pv-side input[data-key^="ceiling-top-edge-"]').last();
  await chHole.fill('40 mm');
  await chHole.press('Enter');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 2, 'CH-1');
  }
  pass("a ceiling with an opening lists the opening's four edges with the outline's four, and the last row raises an edge of the opening: a point at each end, in both browsers");
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('CH-1'));
  pass('Anna deletes the ceiling with an opening, and it is gone from both pages');
}

console.log('\n   Roofs, flat and shape-edited');
// Covers: app/tools/architecture/roof.js app/tools/architecture/roof-shape.js crates/construct-roofs/ crates/construct-api/src/cloud/roofs.rs crates/construct-api/src/cloud/roofs/ crates/construct-regen/src/roofs.rs crates/construct-regen/src/roof_plan.rs
// Anna sketches a flat roof, 3 m by 1.8 m, of the Concrete 200, 100 insulation type (300 mm in all), 300
// mm of overhang on every side; she picks it and puts a point 30 mm down in the middle: an outlet. Both
// plans draw the point with its height and the creases of its four falls (eight lines), and both browsers
// hold the body: every layer follows the top, so it is built down to 31 mm under the outlet (30 mm and the
// square-measured thickness's little more) and up to 300 mm at the corners; the server's rows give its top
// face's highest and lowest points, and no slope area. She lowers one edge by the row of its own; a form
// that rises from an edge is turned back in the server's words (one or the other); she lets go, and only
// then does Ben pick the roof and put a point of his own. Her reset and her undo of it are seen in both
// browsers, and she deletes the roof so the plan ends as it began.
{
  // The plan of Level 1, where the seed building's wall W-101 stands (an earlier section deletes its door D-101); the section before this one left Level 2's open.
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.click('#b-disc');
    await page.click('#disc-menu [data-a="architecture"]');
    await page.waitForSelector('#browser [data-act="view"][data-a="l1"]');
    await page.click('#browser [data-act="view"][data-a="l1"]');
    try {
      await page.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(() => ({
        elements: [...document.querySelectorAll('#pv-canvas g.element')].map((g) => g.dataset.id).slice(0, 12),
        browser: document.querySelector('#browser')?.innerText.slice(0, 200),
        side: document.querySelector('#pv-side')?.innerText.slice(0, 120),
      }));
      console.log(`      ${who}'s page shows no wall W-101 on Level 1: ${JSON.stringify(seen)}`);
      throw error;
    }
  }
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  // What stands on Level 1 now, which Ben's page holds only once it shows that plan.
  const rsKnown = await ben.evaluate(() => [...window.spare.elements.keys()]);
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:roof"]');
  const rsTypeField = '#pv-side select[data-key="roof-type"]';
  await anna.waitForSelector(`${rsTypeField} option[value="roof-concrete-200-insulated"]`, { state: 'attached' });
  await anna.locator(rsTypeField).selectOption({ label: 'Concrete 200, 100 insulation' });
  await anna.waitForSelector('#pv-side [data-roof-layers="roof-concrete-200-insulated"]');
  await anna.locator('#pv-side select[data-key="roof-form"]').selectOption('flat');
  const rsCorners = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
  await floorClicks(anna, [...rsCorners, rsCorners[0]]);
  await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
  await anna.keyboard.press('Enter');
  const rsOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'roof' && !known.includes(p.el.id))?.el.id;
  await ben.waitForFunction(rsOf, rsKnown);
  const rsId = await ben.evaluate(rsOf, rsKnown);
  check(Boolean(rsId), 'Anna sketches a flat roof, 3 m by 1.8 m with 300 mm of overhang, and Ben has it');
  await anna.keyboard.press('Escape');

  const rsPick = async (page) => {
    await page.waitForSelector(`g.element[data-id="${rsId}"] path.roof`, { state: 'attached' });
    const at = await onPlan(page, 8500, -1400);
    await page.mouse.click(at.x, at.y);
    try {
      await page.waitForSelector('#pv-side [data-roof-top-part]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(
        ([px, py]) => {
          const hit = document.elementFromPoint(px, py);
          return {
            under: hit ? `${hit.tagName}.${hit.getAttribute('class') ?? ''} in ${hit.closest('[data-id]')?.dataset.id ?? 'nothing'}` : 'nothing',
            side: document.querySelector('#pv-side')?.innerText.slice(0, 300),
          };
        },
        [at.x, at.y],
      );
      console.log(`      pick of ${rsId} at ${at.x},${at.y} found no shape part: ${JSON.stringify(seen)}`);
      throw error;
    }
    await page.waitForFunction((who) => window.spare.claims.get(who)?.person === window.spare.me.person.id, rsId);
  };
  const rsLetGo = async (page) => {
    await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
    await ben.waitForFunction((who) => !window.spare.claims.has(who), rsId);
    await anna.waitForFunction((who) => !window.spare.claims.has(who), rsId);
  };
  const rsRead = (id) => ben.evaluate((url) => fetch(url).then((r) => r.json()), `${model}/parameters/${id}`);
  const rsShown = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
  const rsPoints = (id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.map((p) => p.id).join(',');
  const rsBody = ([id, low, high]) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === low && window.spare.elements.get(id).shape.bounds.max[2] === high;
  const rsPoint = (id, point) => `[data-roof-top="${id}"] [data-roof-top-point="${point}"]`;

  await rsPick(anna);
  check((await anna.locator('#pv-side [data-roof-top-now]').textContent()) === 'Plain', "Anna's palette says the roof's top is plain");
  await anna.locator('#pv-side input[data-key="roof-top-height"]').fill('-30 mm');
  await anna.locator('#pv-side input[data-key="roof-top-height"]').press('Enter');
  await anna.click('#pv-side [data-key="roof-top-point"]');
  await anna.waitForSelector('#pv-side [data-roof-pick="point"]');
  const rsOutlet = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(rsOutlet.x, rsOutlet.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(rsPoint(rsId, 'p0'), { state: 'attached' });
    await page.waitForFunction(rsBody, [rsId, -31, 300]);
    await page.waitForFunction((id) => document.querySelectorAll(`[data-roof-top="${id}"] line.roof-top-crease`).length === 8, rsId);
    const label = await page.locator(`${rsPoint(rsId, 'p0')} text`).textContent();
    check(label === '-30 mm', `${who}'s plan draws the outlet with its height, ${label}, and its four falls, and holds the body 31 mm under the base at the outlet and 300 mm up at the corners`);
  }
  pass("Anna's outlet lowers the roof's top, and Ben sees the new top");
  const rsRows = await until(
    () => rsRead(rsId),
    (view) => rsShown(view, 'roof.lowest') !== undefined,
    'the server works out the edited roof',
  );
  check(
    rsShown(rsRows, 'roof.highest') === '300 mm' && rsShown(rsRows, 'roof.lowest') === '270 mm' && rsShown(rsRows, 'roof.slope-area') === undefined,
    `the server gives the roof's highest point, ${rsShown(rsRows, 'roof.highest')}, and its lowest, ${rsShown(rsRows, 'roof.lowest')}, and claims no slope area`,
  );
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="roof.lowest"]')?.textContent === '270 mm');
  await shot(ben, 'ben-roof-outlet');

  // An edge lowered by its own row: every point on it, and a point at each end of it.
  const rsEdge = anna.locator('#pv-side input[data-key^="roof-top-edge-"]').first();
  await rsEdge.fill('-60 mm');
  await rsEdge.press('Enter');
  for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 3, rsId);
  const rsLowest = await until(
    () => rsRead(rsId),
    (view) => rsShown(view, 'roof.lowest') === '240 mm',
    'the server reads the lowered edge',
  );
  check(rsShown(rsLowest, 'roof.highest') === '300 mm', "Anna lowers one edge 60 mm in its row: the server's lowest point is 240 mm, the corners of the others still 300 mm");

  // A form that rises from an edge: refused, in the roof's words, and the roof is as it was.
  await anna.locator('#pv-side select[data-key="roof-own-form"]').selectOption('mono');
  // A panel is not drawn again under the control a person is still in: they click away, and it shows the refusal.
  await anna.evaluate(() => document.activeElement?.blur());
  await anna.waitForSelector('#pv-side [data-problem="roof-edit"]');
  const rsRefusal = await anna.locator('#pv-side [data-problem="roof-edit"]').textContent();
  check(
    /a roof either rises from an edge at a pitch or has its shape edited, not both/.test(rsRefusal) &&
      (await anna.evaluate((id) => window.spare.elements.get(id).el.recipe.args.edges.every((edge) => !edge.pitch), rsId)),
    `a pitch on an edited roof is turned back in the server's words, and the roof is as it was: ${rsRefusal}`,
  );

  // Anna lets go; Ben picks the roof and puts a point of his own, 10 mm down.
  await rsLetGo(anna);
  await rsPick(ben);
  await ben.locator('#pv-side input[data-key="roof-top-height"]').fill('-10 mm');
  await ben.locator('#pv-side input[data-key="roof-top-height"]').press('Enter');
  await ben.click('#pv-side [data-key="roof-top-point"]');
  await ben.waitForSelector('#pv-side [data-roof-pick="point"]');
  const rsBen = await onPlan(ben, 9500, -700);
  await ben.mouse.click(rsBen.x, rsBen.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(rsPoint(rsId, 'p3'), { state: 'attached' });
    const label = await page.locator(`${rsPoint(rsId, 'p3')} text`).textContent();
    check(label === '-10 mm', `${who}'s plan draws Ben's point with its height, ${label}`);
  }
  check(
    (await anna.evaluate(rsPoints, rsId)) === 'p0,p1,p2,p3',
    "both people's points are in the roof: Anna's outlet and edge, and Ben's point",
  );
  pass("Ben's point lands on top of Anna's edits once she has let go, and she sees it");
  await rsLetGo(ben);

  // Reset shape, and its undo.
  await rsPick(anna);
  await anna.click('#pv-side [data-key="roof-top-reset"]');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => !document.querySelector(`[data-roof-top="${id}"]`) && !window.spare.elements.get(id)?.el.recipe.args.top, rsId);
    await page.waitForFunction(rsBody, [rsId, 0, 300]);
  }
  pass("Anna's reset takes the shape off, and both browsers hold the plain roof's body, 300 mm up from its base");
  await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.shape.reset');
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  for (const page of [anna, ben]) await page.waitForSelector(rsPoint(rsId, 'p0'), { state: 'attached' });
  pass('and her undo puts the shape back, in both browsers');
  await ben.waitForTimeout(1500);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const mismatched = await page.evaluate(() => window.spare.mismatches);
    if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
    check(mismatched.length === 0, `every body ${name}'s page built, the shape-edited roof included, matches the server's`);
  }

  // The roof deleted: the plan ends as it began.
  await rsLetGo(anna);
  await rsPick(anna);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), rsId);
  pass('Anna deletes her roof, and it is gone from both plans');

  // A roof that rises from an edge shows no shape controls, not even for the moment before its
  // filling comes: a watcher on the page sees none appear while Anna picks it.
  await anna.evaluate(() => {
    const at = (x, y) => ({ id: `m${x}-${y}`, at: [`${x}`, `${y}`] });
    window.spare.edit('roof.create', {
      element: 'RP-1',
      type: 'roof-concrete-200-insulated',
      level: window.spare.level,
      footprint: { outer: [at(7000, -2300), at(10000, -2300), at(10000, -500), at(7000, -500)] },
      form: 'mono',
      pitch: '1:4',
    });
  });
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('RP-1'));
  await anna.waitForSelector('g.element[data-id="RP-1"] path.roof', { state: 'attached' });
  await anna.evaluate(() => {
    window.sawRoofTop = false;
    new MutationObserver(() => {
      if (document.querySelector('#pv-side [data-roof-top-part]')) window.sawRoofTop = true;
    }).observe(document.body, { childList: true, subtree: true });
  });
  const rpAt = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(rpAt.x, rpAt.y);
  await anna.waitForSelector('#pv-side [data-roof-top-pitched]');
  check(
    !(await anna.evaluate(() => window.sawRoofTop)) && (await anna.locator('#pv-side [data-roof-top-part]').count()) === 0,
    'a mono-pitch roof shows words in place of the shape controls, and no control appeared while it was picked',
  );
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('RP-1'));
}


console.log('\n   Walls joined at an angle with doors and windows');
// Covers: app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/tools/architecture/door.js
//   crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/hosting.rs
//   crates/construct-regen/src/inserts.rs crates/construct-regen/src/voids.rs
//   app/tools/architecture/family.js crates/construct-families/ crates/construct-api/src/cloud/families.rs
//   crates/construct-regen/src/families.rs library/ app/tools/project/warnings.js crates/construct-warnings/
//   crates/construct-api/src/cloud/warnings.rs app/core/shapes.js crates/construct-shapes/
//   crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws two walls at an angle in clear ground, the second from the end of the first and
// square to it, so they meet at a corner: the server joins them, each wall's filling naming the
// other, and both pages take it. She puts a door in the first wall with the door tool and lets
// go; Ben puts a window of the library in it with the family tool. The wall stays joined with both
// in it, the server warns of nothing about it, and every body each page built, the joined wall's
// with its openings included, is the server's. On the kernel's run each page builds the wall of
// its joined pieces, each cut round the openings, and draws its joined outline. Ben moves the door
// along the wall once Anna has let go of it, and a fresh load agrees. Nobody changes what the
// other touched in the last 30 s without the other letting go first.
await anna.keyboard.press('Escape');
await ben.keyboard.press('Escape');
// Both in Architecture, on the floor plan of Level 2: Level 1's plan, zoomed to fit, has no clear
// ground left for two walls by now, and Level 2's rooms have room in them. Both pages are in the
// Architecture discipline already (the sections before worked there); each opens Level 2's plan
// and its ribbon's Architecture tab.
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l2"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await page.waitForSelector('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
}
// What each page holds once a change of view has settled: the same set of pieces for three reads
// half a second apart.
const ajSettled = async (page, name) => {
  let last = '';
  let same = 0;
  for (let tries = 0; tries < 120 && same < 3; tries += 1) {
    const now = await page.evaluate(() => JSON.stringify([...window.spare.elements.keys()].sort()));
    same = now === last ? same + 1 : 0;
    last = now;
    await page.waitForTimeout(500);
  }
  check(same >= 3, `${name}'s page has settled on Level 2's pieces before the walls at an angle`);
  return JSON.parse(last);
};
const ajKnown = [...new Set([...(await ajSettled(anna, 'Anna')), ...(await ajSettled(ben, 'Ben'))])];
// Clear ground on Anna's plan: the first place on a 250 mm grid, inside the plan's view, where
// nothing that stands on the level comes within 500 mm of a rectangle 2700 by 2800 mm.
const ajSeek = await anna.evaluate(([w, h]) => {
  const svg = document.querySelector('#pv-canvas svg');
  const r = svg.getBoundingClientRect();
  const back = svg.getScreenCTM().inverse();
  const toModel = (x, y) => {
    const p = svg.createSVGPoint();
    p.x = x;
    p.y = y;
    const m = p.matrixTransform(back);
    return [m.x, m.y];
  };
  const [ax, ay] = toModel(r.left + 60, r.top + 60);
  const [bx, by] = toModel(r.right - 60, r.bottom - 60);
  const [x0, x1, y0, y1] = [Math.min(ax, bx), Math.max(ax, bx), Math.min(ay, by), Math.max(ay, by)];
  const standing = /^(wall\.|door\.|family\.|column|stair|railing|opening\.wall|block)/;
  const boxes = [];
  for (const g of document.querySelectorAll('#pv-canvas g.element[data-id]')) {
    const piece = window.spare.elements.get(g.getAttribute('data-id'));
    if (!standing.test(piece?.el?.recipe?.op ?? '')) continue;
    const s = g.getBoundingClientRect();
    if (s.width === 0 && s.height === 0) continue;
    const [px, py] = toModel(s.left, s.top);
    const [qx, qy] = toModel(s.right, s.bottom);
    boxes.push([Math.min(px, qx), Math.min(py, qy), Math.max(px, qx), Math.max(py, qy)]);
  }
  const clear = (sx, sy) =>
    boxes.every(([bx0, by0, bx1, by1]) => bx1 < sx - 500 || bx0 > sx + w + 500 || by1 < sy - 500 || by0 > sy + h + 500);
  for (let sy = Math.ceil(y0 / 250) * 250; sy + h <= y1; sy += 250) {
    for (let sx = Math.ceil(x0 / 250) * 250; sx + w <= x1; sx += 250) {
      if (clear(sx, sy)) return { at: [sx, sy] };
    }
  }
  return { at: null, view: [x0, x1, y0, y1].map(Math.round), standing: boxes.length };
}, [2700, 2800]);
check(ajSeek.at !== null, `there is clear ground on Anna's plan for two walls at an angle: ${JSON.stringify(ajSeek)}`);
const [ajX, ajY] = ajSeek.at;
// The wall tool puts each point on the plan's 50 mm snap. The first wall runs (2600, 1500), about
// 3002 mm at 30 degrees; the second (-750, 1300) from its end, about 1501 mm, square to it.
const ajStart = [ajX + 100, ajY];
const ajCorner = [ajStart[0] + 2600, ajStart[1] + 1500];
const ajEnd = [ajCorner[0] - 750, ajCorner[1] + 1300];
const ajLength = Math.hypot(2600, 1500);
const ajPoint = (along) => [ajStart[0] + (2600 * along) / ajLength, ajStart[1] + (1500 * along) / ajLength];
// A wall drawn by Anna from `from` to `to` with the wall tool, Shift held on the second point so it
// keeps its angle; she lets go of the tool after it.
const ajDraw = async (from, to, known) => {
  await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend);
  const a = await onPlan(anna, ...from);
  const b = await onPlan(anna, ...to);
  await anna.mouse.click(a.x, a.y);
  await anna.keyboard.down('Shift');
  await anna.mouse.click(b.x, b.y);
  await anna.keyboard.up('Shift');
  await anna.keyboard.press('Escape');
  const want = [...from, ...to];
  const wall = await oeWallAlong(anna, 'Anna', known, want);
  check((await oeWallAlong(ben, 'Ben', known, want)) === wall, `the wall Anna drew from ${from.join(', ')} to ${to.join(', ')} is in Ben's page`);
  return wall;
};
const ajA = await ajDraw(ajStart, ajCorner, ajKnown);
const ajB = await ajDraw(ajCorner, ajEnd, [...ajKnown, ajA]);
const ajWith = async (id) => (await asAnna(`filled/${id}`)).recipe?.args?.joins?.with ?? [];
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the server joins the first wall to the second at their corner');
await mdUntil(() => ajWith(ajB), (with_) => with_.includes(ajA), 'and the second to the first');
await bothTake(ajA, await filledByServer(ajA), "both pages take the server's filling of the first wall, joined at the corner");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Anna's door, by the door tool: the click is the middle of the door, 900 mm along the wall.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:door"]');
await anna.waitForFunction(() => S.tool === 'door');
await mdClick(anna, ...ajPoint(900));
const ajDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(ajDoorOn, ajA);
const ajDoor = await ben.evaluate(ajDoorOn, ajA);
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const ajDrawn = (id) => Boolean(document.querySelector(`g.element[data-id="${id}"] polygon.body`));
await anna.waitForFunction(ajDrawn, ajDoor);
await ben.waitForFunction(ajDrawn, ajDoor);
pass("Anna's door is in the wall at an angle, in both pages");

// Ben's window of the library, by the family tool, 2000 mm along the wall, its sill 900 mm up.
await ben.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
await ben.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
await ben.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Fixed window' });
await ben.waitForSelector('#pv-side select[data-key="family-type"] option', { state: 'attached' });
await ben.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '1200 x 1200' });
await ben.locator('#pv-side input[data-key="family-tool-up"]').fill('900 mm');
await ben.locator('#pv-side input[data-key="family-tool-up"]').press('Enter');
await mdClick(ben, ...ajPoint(2000));
const ajWindowOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === wall)?.el.id;
await anna.waitForFunction(ajWindowOn, ajA);
const ajWindow = await anna.evaluate(ajWindowOn, ajA);
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const ajParts = (id) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await anna.waitForFunction(ajParts, ajWindow);
await ben.waitForFunction(ajParts, ajWindow);
pass("Ben's window is in the wall at an angle, in both pages");

// The wall stays joined with both in it, and the server warns of nothing about it.
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the wall at an angle with its door and window is still joined at the corner');
await bothTake(ajA, await filledByServer(ajA), "both pages take the server's filling of the wall with its door and window, joined");
const ajWarned = async () => (await serverWarnings()).filter((w) => w.elements.includes(ajA) || w.elements.includes(ajB) || w.kind === 'wall.unjoined_at_angle');
check((await ajWarned()).length === 0, `the server warns of nothing about the joined walls at an angle: ${JSON.stringify(await ajWarned())}`);
// On the kernel's run each page builds the wall of its joined pieces and draws its joined outline.
const ajJoinedShape = (page) =>
  page.evaluate((w) => {
    const piece = window.spare.elements.get(w);
    const joins = piece?.fill?.recipe?.args?.joins;
    const shown = piece?.shape?.displays?.[0];
    if (!joins?.layers || !shown) return 'not yet';
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    const outline = joins.outline.map(([x, y]) => [mm(x), mm(y)]);
    const close = shown.outline.length === outline.length && shown.outline.every(([x, y], i) => Math.abs(x - outline[i][0]) <= 1 && Math.abs(y - outline[i][1]) <= 1);
    return JSON.stringify({ parts: shown.parts.length, pieces: joins.layers.flat().length, close });
  }, ajA);
if (process.env.STACK_GEOMETRY === 'kernel') {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    await mdUntil(
      () => ajJoinedShape(page),
      (got) => got !== 'not yet' && JSON.parse(got).close && JSON.parse(got).parts === JSON.parse(got).pieces,
      `${name}'s page builds the wall at an angle of its joined pieces, its openings cut, and draws its joined outline`,
    );
  }
  pass('both pages build the joined wall at an angle piece by piece, its door and window cut, and draw its joined outline');
}
await mdBodiesMatch([ajA, ajB, ajDoor, ajWindow], 'at the joint at an angle');
await shot(anna, 'anna-angled-joined');

// Ben moves the door 300 mm back along the wall, once Anna holds nothing of it.
await ben.waitForFunction((id) => !window.spare.claims.has(id), ajDoor);
await ben.waitForFunction((id) => !window.spare.claims.has(id), ajA);
const ajAlong = (page, id) => page.evaluate((i) => window.spare.elements.get(i).el.props['@host.along'], id);
const ajAlongBefore = await ajAlong(ben, ajDoor);
const ajTail = await onPlan(ben, ...ajPoint(900));
const ajHead = await onPlan(ben, ...ajPoint(600));
await drag(ben, ajDoor, ajHead.x - ajTail.x, ajHead.y - ajTail.y);
await ben.mouse.up();
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.props['@host.along'] !== before, [ajDoor, ajAlongBefore]);
const ajMoved = (Number((await ajAlong(anna, ajDoor)).split(':').pop()) - Number(ajAlongBefore.split(':').pop())) / 6400;
check(Math.abs(ajMoved + 300) <= 100, `Ben moves the door ${ajMoved} mm along the joined wall at an angle, and Anna's page holds it`);
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await mdUntil(() => ajWith(ajA), (with_) => with_.includes(ajB), 'the wall is still joined at the corner with the door moved');
await mdBodiesMatch([ajA, ajB, ajDoor, ajWindow], 'after the door moved along the joined wall');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the joined wall at an angle's included, matches the server's`);
}
await shot(ben, 'ben-angled-joined');

// A fresh load agrees: the same joined wall, its door and its window, as the server builds them.
const ajFresh = await signIn('anna');
await ajFresh.click('#browser [data-act="view"][data-a="l2"]');
await ajFresh.waitForSelector('#pv-canvas g.element[data-id="W-201"]');
await ajFresh.waitForFunction(ajParts, ajWindow);
await ajFresh.waitForFunction(ajDrawn, ajDoor);
for (const id of [ajA, ajDoor, ajWindow]) {
  await mdUntil(
    async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await ajFresh.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
    ([server, here]) => Boolean(server) && server === here,
    `a fresh load builds ${id} as the server does`,
  );
}
await ajFresh.waitForTimeout(1500);
const ajFreshMismatched = await ajFresh.evaluate(() => window.spare.mismatches);
if (ajFreshMismatched.length) console.log(`      bodies that differ on the fresh load's page: ${JSON.stringify(ajFreshMismatched).slice(0, 4000)}`);
check(ajFreshMismatched.length === 0, "a fresh load's bodies, the joined wall at an angle's included, match the server's");
await ajFresh.context().close();
pass('a fresh load builds the joined wall at an angle, its door and its window as the server does');

console.log('\n   A read of the warnings that never answers, or fails, is asked again');
// Covers: app/tools/project/warnings.js crates/construct-warnings/ crates/construct-api/src/cloud/warnings.rs
{
// A read that hangs is given up after the page's limit and asked again about a second later; a read
// that fails is asked once more and then left until the next entry, never in a loop; a read on its
// way is the only one, and an entry that lands inside it makes one more follow it; leaving a model
// aborts its read and clears what the page held of reading, so the next model's warnings are not
// kept waiting. Every step is held or failed on the page's side, so each fails if the page does
// otherwise, however fast the computer.
const wrUrl = '**/models/arch-model/warnings';
const wrOk = () =>
  anna.evaluate(() => window.spare.asking.filter((a) => a.path.endsWith('/warnings') && a.status === 200).length);
const wrReads = () => anna.evaluate(() => window.spare.warnReads.map((r) => ({ at: r.at, end: r.end, ok: r.ok })));
const wrEntries = () => anna.evaluate(() => window.spare.warnEntries);
const wrSettled = () => anna.waitForFunction(() => window.spare.warningsSettled(), null, { timeout: 25000 });
const wrAgree = () =>
  anna.evaluate(async () => {
    const c = window.spare;
    const server = await fetch(`/api/projects/${c.project}/models/${c.model.id}/warnings`).then((r) => r.json());
    const ids = (list) => JSON.stringify((list ?? []).map((w) => w.identity));
    return ids(server.warnings) === ids(c.warnings);
  });
let wrGrid = 0;
const wrEdit = async () => {
  wrGrid += 1;
  await ben.evaluate(
    (n) => window.spare.edit('grid.create', { grid: `G-wr${n}`, name: `Wr${n}`, x0: `${30000 + 1000 * n}`, y0: '0', x1: `${30000 + 1000 * n}`, y1: '5000' }),
    wrGrid,
  );
  await ben.waitForFunction(() => window.spare.pending.length === 0);
};
const wrLimit = (ms) => anna.evaluate((limit) => { window.spare.warnLimitMs = limit; }, ms);
// Ben's edit reaches Anna's page when her page counts its entry; until then settled says nothing of
// it, since a page at rest is settled. Counting the entry and setting its read due happen together.
const wrArrived = (before) =>
  anna.waitForFunction((n) => window.spare.warnEntries > n, before, { timeout: 15000 });
await wrSettled();

// A read that never answers: given up at the limit, asked again after about a second.
await wrLimit(3000);
let wrHung = 0;
await anna.route(wrUrl, (route) => {
  wrHung += 1;
  // The first never answers; the route stays in place till the retry is over, because taking it away
  // would let a request held in it go on.
  if (wrHung > 1) route.continue();
});
const wrBefore = await wrOk();
const wrEntries0 = await wrEntries();
const wrReads0 = (await wrReads()).length;
await wrEdit();
await until(async () => wrHung, (n) => n >= 1, 'the page asks for the warnings and the request reaches the route');
check(wrHung === 1, 'a read of the warnings that never answers is on its way');
await wrSettled();
await anna.unroute(wrUrl);
check(wrHung === 2, `it was asked again, once (${wrHung} asks)`);
check((await wrOk()) > wrBefore, 'it is given up and asked again, and the second read is answered');
check((await wrEntries()) - wrEntries0 === 1, 'one entry asked for a read, so nothing but the retry asked for the second read');
const [wrGivenUp, wrRetry, ...wrMore] = (await wrReads()).slice(wrReads0);
check(wrMore.length === 0 && wrRetry?.ok === true, 'the hung read and its retry are the only reads, and the retry is answered');
const wrAborted = wrGivenUp.end - wrGivenUp.at;
check(!wrGivenUp.ok && wrAborted >= 2900 && wrAborted <= 5000, `the hung read was given up at the page's limit, 3000 ms (${wrAborted} ms)`);
const wrWaited = wrRetry.at - wrGivenUp.end;
check(wrWaited >= 900 && wrWaited <= 4000, `and asked again about a second later (${wrWaited} ms), not at once`);
check(await wrAgree(), "and Anna's list is the server's");

// A read that fails: asked once more after about a second, then not again.
let wrFailed = 0;
await anna.route(wrUrl, (route) => {
  wrFailed += 1;
  return route.abort();
});
const wrEntries1 = await wrEntries();
const wrReads1 = (await wrReads()).length;
await wrEdit();
await anna.waitForFunction(() => window.spare.warnFailed > 0, null, { timeout: 15000 });
await wrSettled();
check(wrFailed === 2, `a read that fails is asked once more and no more (asked ${wrFailed} times)`);
check((await wrEntries()) - wrEntries1 === 1, 'one entry asked for a read, so only the failure asked for the second read');
const [wrFirstTry, wrSecondTry] = (await wrReads()).slice(wrReads1);
const wrGap = wrSecondTry.at - wrFirstTry.end;
check(wrGap >= 900 && wrGap <= 4000, `the second try came about a second after the first failed (${wrGap} ms), not at once`);
await anna.waitForTimeout(3000);
check(wrFailed === 2, 'and the page does not go on asking while the failures last');
await anna.unroute(wrUrl);
const wrMid = await wrOk();
const wrEntries2 = await wrEntries();
await wrEdit();
await wrArrived(wrEntries2);
await wrSettled();
check((await wrOk()) > wrMid, 'the next entry makes it read again');
check(await wrAgree(), "and Anna's list is the server's again");

// A read held on its way: an entry landing inside it starts no second read, and one follows it.
await wrLimit(15000);
let wrHeld = null;
let wrHeldAsks = 0;
await anna.route(wrUrl, (route) => {
  wrHeldAsks += 1;
  if (wrHeldAsks === 1) wrHeld = route;
  else route.continue();
});
const wrReads2 = (await wrReads()).length;
await wrEdit();
await until(async () => wrHeld, (route) => route !== null, 'the held read reaches the route');
const wrEntries3 = await wrEntries();
await wrEdit(); // lands inside the read that is on its way
// It reaches Anna's page, and the read it asks for comes due (its timer has run) while the held read
// is on its way: whatever the page does with it, it has done by then.
await anna.waitForFunction(
  (n) => window.spare.warnEntries > n && window.spare.warnTimer === null,
  wrEntries3,
  { timeout: 15000 },
);
check(wrHeldAsks === 1, 'an entry landing inside a read of the warnings starts no second read');
const wrOnItsWay = (await wrReads()).slice(wrReads2).filter((read) => read.end === null).length;
check(wrOnItsWay === 1, 'and the page has just the one read on its way');
await wrHeld.continue();
await wrSettled();
check(wrHeldAsks === 2, `and once it is over one more read follows, for the entry that landed inside it (${wrHeldAsks} asks)`);
check(await wrAgree(), "and Anna's list is the server's after it");
await anna.unroute(wrUrl);

// Leaving a model whose read never answers: the next model's warnings do not wait for it.
await wrLimit(8000);
let wrStuck = 0;
await anna.route(wrUrl, () => {
  wrStuck += 1;
});
await wrEdit();
await until(async () => wrStuck, (n) => n >= 1, 'the read of the Arch model reaches the route');
await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
const wrNext = await anna
  .waitForFunction(() => window.spare.model?.id === 'interiors-model' && window.spare.warnings !== null, null, { timeout: 5000 })
  .then(() => true, () => false);
check(wrNext, "after leaving a model whose read never answers, the next model's warnings come without waiting for it");
await wrSettled();
await anna.unroute(wrUrl);

// A failure on one model is not held against the next: the next model's read is tried once more.
// Anna leaves the Arch model for the Interiors model while the Arch model is still opening (its claims
// are held here till she has), as a person on a slow computer does. What the Arch opening goes on to
// do when its claims come must not be done at all: not a third read of the Interiors model's warnings,
// not its claims written over the Interiors model's, not its links, pieces or watches kept.
// Ben holds a claim in the Arch model, so that the two models' claims differ.
await ben.evaluate(() => window.spare.edit('element.claim', { element: 'D-101' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
const wrClaimKeys = (model) =>
  anna.evaluate(
    async (id) => {
      const c = window.spare;
      const claims = await fetch(`/api/projects/${c.project}/models/${id}/claims`).then((r) => r.json());
      return Object.keys(claims).sort();
    },
    model,
  );
const wrArchKeys = await wrClaimKeys('arch-model');
check(wrArchKeys.length > 0, `the Arch model holds a claim (${wrArchKeys.join(' ')}), so its claims are not the Interiors model's`);
let wrClaimsAsked = 0;
let wrReleaseClaims = () => {};
const wrClaimsHeld = new Promise((done) => {
  wrReleaseClaims = done;
});
await anna.route('**/models/arch-model/claims', async (route) => {
  wrClaimsAsked += 1;
  await wrClaimsHeld;
  await route.continue();
});
await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'arch-model');
await until(async () => wrClaimsAsked, (n) => n >= 1, 'the Arch opening asks for its claims');
await wrSettled();
await wrLimit(3000);
await anna.route(wrUrl, (route) => route.abort());
await wrEdit();
await anna.waitForFunction(() => window.spare.warnFailed > 0, null, { timeout: 15000 });
await wrSettled();
let wrOther = 0;
await anna.route('**/models/interiors-model/warnings', (route) => {
  wrOther += 1;
  return route.abort();
});
await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'interiors-model');
await until(async () => wrOther, (n) => n >= 1, 'the next model asks for its warnings');
await wrSettled();
check(wrClaimsAsked === 1, 'the Arch opening is still waiting for its claims, held, while the Interiors model is open: it was overtaken');
// An answer is counted (spare.asking) before the code that asked for it goes on, so once the held
// claims are counted, what the Arch opening does with them on the spot is done. What it would go on
// to do later (its links, then its tools' opening and a third read of the Interiors model's warnings)
// starts with a read, and every read Anna's page asks for is noted as it asks (window.fetch watched):
// so it shows at once, where its answer would come only later.
const wrAnswers = (path) => anna.evaluate((p) => window.spare.asking.filter((a) => a.path === p).length, path);
const wrAnswered = (path, before) =>
  anna.waitForFunction(([p, n]) => window.spare.asking.filter((a) => a.path === p).length > n, [path, before], { timeout: 15000 });
const wrWatchReads = () =>
  anna.evaluate(() => {
    const c = window.spare;
    if (c.readsAsked) return;
    c.readsAsked = [];
    const fetchBefore = window.fetch;
    window.fetch = (path, options) => {
      c.readsAsked.push(String(path));
      return fetchBefore(path, options);
    };
  });
const wrReadsNow = () => anna.evaluate(() => window.spare.readsAsked.length);
// The reads of a model or a package asked since `from`: a package open holds no model, so it asks none.
const wrReadsSince = (from) =>
  anna.evaluate((n) => window.spare.readsAsked.slice(n).filter((path) => path.includes('/models/') || path.includes('/packages/')), from);
await wrWatchReads();
const wrClaimsReads = await wrReadsNow();
const wrClaimsBefore = await wrAnswers('arch-model/claims');
wrReleaseClaims();
await wrAnswered('arch-model/claims', wrClaimsBefore);
// Of any model: what it reads next it asks under the model open by then (its links read names the
// Interiors model), and Anna's page, settled on the Interiors model, asks nothing of its own here.
const wrGoneOn = await wrReadsSince(wrClaimsReads);
check(wrGoneOn.length === 0, `once its claims come, the overtaken Arch opening reads nothing more: not links, nor what follows them (${wrGoneOn.join(' ')})`);
await wrSettled();
check(wrOther === 2, `the failures on the Arch model are not held against the next: its read is tried once more (${wrOther} asks)`);
const wrNow = await anna.evaluate(() => ({
  model: window.spare.model?.id,
  claims: [...window.spare.claims.keys()].sort(),
  links: JSON.stringify(window.spare.links),
  linked: [...window.spare.linked.keys()],
  watching: [...window.spare.watching],
}));
const wrInteriorsLinks = await anna.evaluate(
  (url) => fetch(url).then((r) => r.json()),
  `/api/projects/example-1/models/interiors-model/links`,
);
const wrInteriorsLive = wrInteriorsLinks.filter((link) => link.kind === 'live').map((link) => link.model);
check(wrNow.model === 'interiors-model', 'Anna is on the Interiors model');
check(
  wrNow.claims.join() === (await wrClaimKeys('interiors-model')).join(),
  `the claims Anna's page holds are the Interiors model's, not the Arch model's late ones (${wrNow.claims.join(' ')})`,
);
check(wrNow.links === JSON.stringify(wrInteriorsLinks), "the links Anna's page holds are the Interiors model's");
check(
  wrNow.linked.includes('arch-model') === wrInteriorsLive.includes('arch-model') &&
    wrNow.watching.includes('arch-model') === wrInteriorsLive.includes('arch-model'),
  'and the Arch model is neither held as linked nor watched, unless the Interiors model links it',
);
const wrThird = (await wrReadsSince(wrClaimsReads)).filter((path) => path.includes('/models/interiors-model/warnings'));
check(wrThird.length === 0, `and by now no third read of the Interiors model's warnings has begun (${wrThird.length})`);
await ben.evaluate(() => window.spare.edit('element.release', { element: 'D-101' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
await anna.unroute(wrUrl);
await anna.unroute('**/models/interiors-model/warnings');
await anna.unroute('**/models/arch-model/claims');
await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'arch-model');
// Opened to the end: the model is set before its pieces, claims and links load, and only then does
// the warnings tool read, so settled alone would be true before the first read has begun.
await anna.waitForFunction(() => window.spare.warnings !== null && window.spare.warningsSettled(), null, { timeout: 25000 });
check(await wrAgree(), "and back on the Arch model Anna's list is the server's");
// An opening overtaken while it reads its links, and a link added whose links read is overtaken, write
// nothing into what is open after them. A package is opened over each, because a package holds no model:
// its page holds no links, no linked model, no fixed file and watches neither of the two models, so
// anything of the held one that is written shows. Each hold is released in a finally.
const wrHoldLinks = async (model) => {
  let asked = 0;
  let open = () => {};
  const gate = new Promise((done) => {
    open = done;
  });
  const url = `**/models/${model}/links`;
  await anna.route(url, async (route) => {
    if (route.request().method() !== 'GET') return route.continue();
    asked += 1;
    await gate;
    return route.continue();
  });
  return {
    asked: () => asked,
    release: () => open(),
    drop: async () => {
      open();
      await anna.unroute(url);
    },
  };
};
const wrHoldsNothing = async (what) => {
  const held = await anna.evaluate(() => ({
    model: window.spare.model?.id ?? null,
    links: window.spare.links.length,
    linked: [...window.spare.linked.keys()],
    fixed: [...window.spare.fixed.keys()],
    watching: [...window.spare.watching].filter((id) => id === 'arch-model' || id === 'interiors-model'),
  }));
  check(held.model === null, `${what}: a package is open`);
  check(
    held.links === 0 && held.linked.length === 0 && held.fixed.length === 0,
    `${what}: the page holds no links, linked models or fixed files (${JSON.stringify(held)})`,
  );
  check(held.watching.length === 0, `${what}: the page watches neither model (${held.watching.join(' ')})`);
};
// A package open to the end: no model, and its file in (Workshop's state says so once it is), so that
// no read of its own is still to come when a held one is let through.
const wrOpenPackage = async () => {
  await anna.locator('[data-act="stackpackage"]').first().click();
  await anna.waitForFunction(() => window.spare.model === null && window.spare.workshop.state().fixed, null, { timeout: 15000 });
};
// A held links read let through once the package is open: it writes nothing, and nothing more is read
// for it. A fixed link's file read, or a live link's pieces, would show among the reads at once, though
// what it would write comes only later.
const wrLetThrough = async (hold, what) => {
  const reads = await wrReadsNow();
  const before = await wrAnswers('interiors-model/links');
  hold.release();
  await wrAnswered('interiors-model/links', before); // the held answer comes, and what asked for it would go on
  const more = await wrReadsSince(reads);
  check(more.length === 0, `${what}: nothing is read for the held links once they come (${more.join(' ')})`);
  await wrHoldsNothing(what);
};
const wrOpenModel = async (id) => {
  await anna.locator(`[data-act="stackmodel"][data-model="${id}"]`).click();
  await anna.waitForFunction((model) => window.spare.model?.id === model, id);
  await anna.waitForFunction(() => window.spare.warnings !== null && window.spare.warningsSettled(), null, { timeout: 25000 });
};

// A link added to the Interiors model (which makes the live link to the Arch model that the next hold
// needs), its links read held, a package opened before it comes.
await wrOpenModel('interiors-model');
const wrAddHold = await wrHoldLinks('interiors-model');
try {
  await anna.locator('#pal-browser [data-act="stacklink"]').first().click();
  await anna.locator('#dlg-b li', { hasText: 'Arch model: live' }).locator('[data-act="stackpick"]').click();
  await until(async () => wrAddHold.asked(), (n) => n >= 1, 'the links read after the added link is on its way');
  await wrOpenPackage();
  check(wrAddHold.asked() === 1, 'the links read of the Interiors model was still held when the package was opened: the added link was overtaken');
  await wrLetThrough(wrAddHold, 'after a link was added to the Interiors model and a package opened before its links came');
} finally {
  await wrAddHold.drop();
}

// An opening of the Interiors model (which now links the Arch model live), held at its links read,
// overtaken by a package.
const wrOpenHold = await wrHoldLinks('interiors-model');
try {
  await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
  await until(async () => wrOpenHold.asked(), (n) => n >= 1, 'the Interiors opening asks for its links');
  await wrOpenPackage();
  check(wrOpenHold.asked() === 1, 'the Interiors opening was still waiting for its links when the package was opened: it was overtaken');
  await wrLetThrough(wrOpenHold, 'after the Interiors opening was overtaken at its links read');
} finally {
  await wrOpenHold.drop();
}
await wrOpenModel('arch-model');
check(await wrAgree(), "and back on the Arch model once more Anna's list is the server's");
await wrLimit(20000);
}

console.log('\n   An answer that comes after what asked for it was left changes nothing');
// Covers: app/core/state.js app/core/open.js app/core/hub.js app/core/browser.js app/core/channel.js
//  app/core/shapes.js app/core/dialogs.js app/core/parameters.js app/tools/architecture/wall.js app/tools/architecture/ceiling.js
//  app/tools/architecture/curtain.js app/tools/architecture/floor.js app/tools/architecture/roof.js
//  app/tools/architecture/grid.js app/tools/workshop/elements.js app/tools/architecture/family.js
//  app/tools/architecture/area.js app/tools/architecture/room.js app/tools/architecture/railing.js
//  app/tools/architecture/column.js app/tools/architecture/stair.js app/tools/project/levels.js
{
// Each answer here is held on the page's side (fetched from the server, then kept back), the person
// moves on before it comes (opens a package, another model, another hub), and only then is it let
// through. A page counts an answer (spare.asking) before the code that asked for it goes on, so each
// check reads what the page holds once that code has done what it does with it there and then: none
// waits a fixed time. What a late answer must not do is checked, not waited for: kept, drawn, said
// or read on from.
const laHold = async (page, url, method = 'GET') => {
  let asked = 0;
  let last = null;
  let open = false;
  const gates = []; // each read held, in the order the page asked for it: what lets it through
  const waiting = []; // each wait for the page to have asked so many times
  const hold = async (route) => {
    if (route.request().method() !== method) return route.fallback();
    asked += 1;
    last = new URL(route.request().url()).pathname.split('/').slice(-2).join('/'); // as spare.asking names it
    let letThrough = () => {};
    const gate = new Promise((done) => {
      letThrough = done;
    });
    gates.push(letThrough);
    if (open) letThrough();
    for (const wait of waiting) if (asked >= wait.n) wait.done();
    try {
      const response = await route.fetch();
      await gate;
      await route.fulfill({ response });
    } catch {
      // the page was closed while it was held
    }
  };
  await page.route(url, hold);
  const release = () => {
    open = true;
    for (const letThrough of gates) letThrough();
  };
  return {
    asked: () => asked,
    path: () => last,
    // Once the page has asked `n` times (each of those reads held); it fails, saying `what`, when the
    // page has not within the 15 s a page is given here to show what it should.
    whenAsked: (n, what) =>
      new Promise((done, fail) => {
        if (asked >= n) return done();
        const late = setTimeout(() => fail(new Error(`FAILED: ${what} (asked ${asked} times)`)), 15000);
        waiting.push({
          n,
          done: () => {
            clearTimeout(late);
            done();
          },
        });
      }),
    // Lets the `n`th read through (the first is 1), the others still held.
    letThrough: (n) => gates[n - 1](),
    release,
    drop: async () => {
      release();
      await page.unroute(url, hold);
    },
  };
};
const laAnswers =(page, path) => page.evaluate((p) => window.spare.asking.filter((a) => a.path === p).length, path);
const laAnswered = (page, path, before, count = 1) =>
  page.waitForFunction(([p, n]) => window.spare.asking.filter((a) => a.path === p).length >= n, [path, before + count], { timeout: 15000 });
// The same, holding only the first read of `url` and answering it as `answer` says: `{ status }` fails
// it, `{ json }` changes what it says (so that an answer that must not be taken shows if it is); later
// reads go through as they are.
const laHoldFirst = async (page, url, answer) => {
  let asked = 0;
  let open = () => {};
  const gate = new Promise((done) => {
    open = done;
  });
  const hold = async (route) => {
    if (route.request().method() !== 'GET') return route.fallback();
    asked += 1;
    if (asked > 1) return route.fallback();
    try {
      const response = await route.fetch();
      // A changed answer is sent without the server's headers: its length is not theirs.
      const json = answer.json ? answer.json(await response.json()) : undefined;
      await gate;
      if (answer.status) await route.fulfill({ status: answer.status, json: { error: 'Held, then failed.' } });
      else if (answer.json) await route.fulfill({ status: response.status(), json });
      else await route.fulfill({ response });
    } catch {
      // the page was closed while it was held
    }
  };
  await page.route(url, hold);
  return {
    asked: () => asked,
    release: () => open(),
    drop: async () => {
      open();
      await page.unroute(url, hold);
    },
  };
};
// Every read a page asks for, in order, as it asks: what a late answer goes on to read shows here
// at once, where its answer would come only later.
const laWatchReads = (page) =>
  page.evaluate(() => {
    const c = window.spare;
    if (c.readsAsked) return;
    c.readsAsked = [];
    const fetchBefore = window.fetch;
    window.fetch = (path, options) => {
      c.readsAsked.push(String(path));
      return fetchBefore(path, options);
    };
  });
const laReadsNow = (page) => page.evaluate(() => window.spare.readsAsked.length);
const laReadsOf = (page, from, model) =>
  page.evaluate(([n, m]) => window.spare.readsAsked.slice(n).filter((path) => path.includes(`/models/${m}/`)), [from, model]);
// Whether `key` (a kept read's) names the opening open now: core/state.js's openKey.
const laOfOpen = (page, name) =>
  page.evaluate((k) => {
    const c = window.spare;
    const key = k.split('.').reduce((at, part) => at?.[part], c);
    return typeof key === 'string' && key.startsWith(`${c.project}/${c.model?.id ?? ''}/${c.opening}/`);
  }, name);
// Whether a kept read's key, once it has come, names `model` (whichever opening it was read in).
const laNamesModel = (page, name, model) =>
  page
    .waitForFunction(
      ([k, m]) => {
        const key = k.split('.').reduce((at, part) => at?.[part], window.spare);
        return typeof key === 'string' && key.split('/').includes(m);
      },
      [name, model],
      { timeout: 15000 },
    )
    .then(() => true, () => false);
const laHasOpen = (page, name) =>
  page
    .waitForFunction(
      (k) => {
        const c = window.spare;
        const key = k.split('.').reduce((at, part) => at?.[part], c);
        return typeof key === 'string' && key.startsWith(`${c.project}/${c.model?.id ?? ''}/${c.opening}/`);
      },
      name,
      { timeout: 15000 },
    )
    .then(() => true, () => false);
const laToast = (page) => page.evaluate(() => document.getElementById('toast-m')?.textContent ?? '');
const laClick = async (page, x, y) => {
  const at = await page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = mx;
    point.y = my;
    const screen = point.matrixTransform(svg.getScreenCTM());
    return { x: screen.x, y: screen.y };
  }, [x, y]);
  // Where a person would click: once nothing (a toast, a note) covers that spot of the plan.
  await page.waitForFunction(([px, py]) => document.elementFromPoint(px, py)?.closest('#pv-canvas svg'), [at.x, at.y]);
  await page.mouse.click(at.x, at.y);
};
// A package open to the end: no model, and its file in (Workshop's state says so once it is).
const laOpenPackage = async (page) => {
  await page.locator('[data-act="stackpackage"]').first().click();
  await page.waitForFunction(() => window.spare.model === null && window.spare.workshop.state().fixed, null, { timeout: 15000 });
};
const laOpened = (page, id) =>
  page.waitForFunction(
    (model) => window.spare.model?.id === model && window.spare.warnings !== null && window.spare.warningsSettled(),
    id,
    { timeout: 25000 },
  );
const laOpenModel = async (page, id) => {
  await page.locator(`[data-act="stackmodel"][data-model="${id}"]`).click();
  await laOpened(page, id);
};
const laAgree = (page) =>
  page.evaluate(async () => {
    const c = window.spare;
    const server = await fetch(`/api/projects/${c.project}/models/${c.model.id}/warnings`).then((r) => r.json());
    const ids = (list) => JSON.stringify((list ?? []).map((w) => w.identity));
    return ids(server.warnings) === ids(c.warnings);
  });

// 1. A link Anna adds to the Interiors model, its answer held, and a package opened before it comes:
// the link is the server's, and the page neither reads the model's links for it nor says anything
// (core/browser.js, the added link's own check that the model is still open).
await laOpenModel(anna, 'interiors-model');
await laWatchReads(anna);
const laPost = await laHold(anna, '**/models/interiors-model/links', 'POST');
try {
  await anna.locator('#pal-browser [data-act="stacklink"]').first().click();
  await anna.locator('#dlg-b li', { hasText: 'Shared' }).first().locator('[data-act="stackpick"]').click();
  await until(async () => laPost.asked(), (n) => n >= 1, 'the link Anna adds to the Interiors model is on its way');
  await laOpenPackage(anna);
  const toast = await laToast(anna);
  const reads = await laReadsNow(anna);
  const answers = await laAnswers(anna, 'interiors-model/links');
  laPost.release();
  await laAnswered(anna, 'interiors-model/links', answers);
  const said = await laToast(anna);
  check(said === toast, `the added link's answer comes once a package is open, and the page says nothing of it (it says "${said}")`);
  const more = await laReadsOf(anna, reads, 'interiors-model');
  check(more.length === 0, `nor reads anything of the Interiors model for it (${more.join(' ')})`);
  const held = await anna.evaluate(() => ({ links: window.spare.links.length, linked: window.spare.linked.size, fixed: window.spare.fixed.size }));
  check(held.links === 0 && held.linked === 0 && held.fixed === 0, `and holds none of its links (${JSON.stringify(held)})`);
} finally {
  await laPost.drop();
}

// 2. A package opened, its file held, and the Arch model opened before the file comes: the model
// opens to the end, and the file, when it comes, changes nothing (core/open.js, openPackage). The
// package is one the Arch model does not link: holding every package's file would hold the Arch
// model's own linked files too, and its opening would wait at its links, short of its warnings, as
// it would on a network that slow.
await laOpenModel(anna, 'arch-model');
const laLinked = await anna.evaluate(() =>
  window.spare.links.filter((link) => link.kind !== 'live').map((link) => `${link.team}/${link.kind}/${link.package}`),
);
const laListed = await anna
  .locator('[data-act="stackpackage"]')
  .evaluateAll((buttons) => buttons.filter((b) => b.offsetParent !== null).map((b) => ({ id: b.dataset.a, team: b.dataset.team, folder: b.dataset.folder })));
const laPackage = laListed.find((p) => !laLinked.includes(`${p.team}/${p.folder}/${p.id}`));
check(Boolean(laPackage), `a package the Arch model does not link is listed (${laListed.map((p) => p.id).join(' ')}; it links ${laLinked.join(' ')})`);
const laFile = await laHold(anna, `**/teams/${laPackage.team}/folders/${laPackage.folder}/packages/${laPackage.id}/file`);
try {
  await anna
    .locator(`[data-act="stackpackage"][data-a="${laPackage.id}"][data-team="${laPackage.team}"][data-folder="${laPackage.folder}"]`)
    .click();
  await until(async () => laFile.asked(), (n) => n >= 1, `the file of ${laPackage.id} is on its way`);
  check(await anna.evaluate(() => window.spare.model === null), `${laPackage.id} is opening: the page holds no model`);
  await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
  const opened = await laOpened(anna, 'arch-model').then(() => true, () => false);
  check(opened, "the Arch model, opened before the package's file came, opens to the end and reads its warnings");
  check(await laAgree(anna), "and Anna's list of its warnings is the server's");
  check(laFile.asked() === 1, "while the package's file is still held");
  const toast = await laToast(anna);
  const answers = await laAnswers(anna, `${laPackage.id}/file`);
  laFile.release();
  await laAnswered(anna, `${laPackage.id}/file`, answers);
  const now = await anna.evaluate(() => ({
    model: window.spare.model?.id,
    readOnly: window.spare.readOnly,
    packaged: [...window.spare.elements.values()].filter((piece) => piece.seq === 0).map((piece) => piece.el.id),
  }));
  check(now.model === 'arch-model' && !now.readOnly, 'when the file comes, the Arch model is still the one open, open to change');
  check(now.packaged.length === 0, `nothing of the package is put among its pieces (${now.packaged.join(' ')})`);
  const said = await laToast(anna);
  check(said === toast, `and the page says nothing of a fixed version (it says "${said}")`);
} finally {
  await laFile.drop();
}

// 3. A page of Anna's own, loaded now, so that it has read no tool's types and no catalog yet.
const la = await signIn('anna');
await la.click('#b-disc');
await la.click('#disc-menu [data-a="architecture"]');
await la.click('#browser [data-act="view"][data-a="l1"]');
await la.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
await laWatchReads(la);

// 3a. The Types dialog's read of the model's catalog, held; the dialog closed and a package opened
// before it comes: the catalog is not kept, and nothing more is read for the dialog (core/dialogs.js).
await la.evaluate(() => select('W-101'));
await la.waitForFunction(() => window.spare.params?.view.element === 'W-101', null, { timeout: 15000 });
const laCategory = await la.evaluate(() => window.spare.params.view.category?.id ?? null);
check(laCategory !== null, 'the selected wall W-101 has a category');
await la.waitForFunction((id) => window.spare.typeList?.view.category?.id === id, laCategory, { timeout: 15000 });
check(await la.evaluate(() => window.spare.catalog === null), "the page has not read the Arch model's catalog");
const laCatalog = await laHold(la, '**/models/arch-model/catalog');
try {
  await la.locator('#pv-side [data-act="stacktypes"]').first().click();
  await until(async () => laCatalog.asked(), (n) => n >= 1, "the Types dialog asks for the Arch model's catalog");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await laOpenPackage(la);
  const reads = await laReadsNow(la);
  const answers = await laAnswers(la, 'arch-model/catalog');
  laCatalog.release();
  await laAnswered(la, 'arch-model/catalog', answers);
  check(await la.evaluate(() => window.spare.catalog === null), 'the catalog that comes once a package is open is not kept');
  const more = await laReadsOf(la, reads, 'arch-model');
  check(more.length === 0, `and nothing more is read of the Arch model for the dialog (${more.join(' ')})`);
} finally {
  await laCatalog.drop();
}

// 3a2. The same read held again, the dialog closed and the model kept open: the catalog that comes is
// kept, as the open model's, and the closed dialog reads nothing more for itself (core/dialogs.js).
await laOpenModel(la, 'arch-model');
await la.evaluate(() => select('W-101'));
await la.waitForFunction((id) => window.spare.params?.view.element === 'W-101' && window.spare.typeList?.view.category?.id === id, laCategory, {
  timeout: 15000,
});
const laCatalogKept = await laHold(la, '**/models/arch-model/catalog');
try {
  await la.locator('#pv-side [data-act="stacktypes"]').first().click();
  await until(async () => laCatalogKept.asked(), (n) => n >= 1, "the Types dialog asks for the Arch model's catalog again");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  const reads = await laReadsNow(la);
  const answers = await laAnswers(la, 'arch-model/catalog');
  laCatalogKept.release();
  await laAnswered(la, 'arch-model/catalog', answers);
  check(await la.evaluate(() => window.spare.catalog?.model === 'arch-model'), "the catalog that comes once the dialog is closed is kept, as the open model's");
  const more = (await laReadsOf(la, reads, 'arch-model')).filter((path) => path.includes('/types'));
  check(more.length === 0, `and the closed dialog reads no types for itself (${more.join(' ')})`);
} finally {
  await laCatalogKept.drop();
}

// 3a3. The Levels dialog's read of the Arch model's levels, held; the dialog closed and the Interiors
// model opened, whose own Levels dialog reads its levels first; then the Arch model's come: the levels
// the page knows (what the properties palette and the header name a level by) stay the Interiors
// model's (core/dialogs.js).
const laLevels = await laHold(la, '**/models/arch-model/levels');
try {
  await la.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await la.locator('#ribbon [data-act="stacklevels"]').click();
  await until(async () => laLevels.asked(), (n) => n >= 1, "the Levels dialog asks for the Arch model's levels");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await laOpenModel(la, 'interiors-model');
  await la.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await la.locator('#ribbon [data-act="stacklevels"]').click();
  const first = await laNamesModel(la, 'levelList.key', 'interiors-model');
  check(first, "the Interiors model's Levels dialog reads its levels, and the page knows them");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  const answers = await laAnswers(la, 'arch-model/levels');
  const held = laLevels.asked();
  laLevels.release();
  await laAnswered(la, 'arch-model/levels', answers, held);
  const known = (await la.evaluate(() => window.spare.levelList?.key ?? null))?.split('/') ?? [];
  check(
    known.includes('interiors-model') && !known.includes('arch-model'),
    `the Arch model's levels come once the Interiors model's are known, and the levels the page knows stay the Interiors model's (${known.join('/')})`,
  );
} finally {
  await laLevels.drop();
}

// 3b. Back on the Arch model after other things were open: what the page had read of it (the selected
// wall's parameters, its category's types, the wall types) is read again, not left waiting on a read
// long over (core/state.js: a read is kept under a key that names the opening it was asked in).
await laOpenModel(la, 'arch-model');
await la.evaluate(() => select('W-101'));
const laParamsAgain = await la
  .waitForFunction(() => window.spare.params?.view.element === 'W-101', null, { timeout: 15000 })
  .then(() => true, () => false);
check(laParamsAgain, "back on the Arch model, the selected wall's parameters are read again and shown");
const laTypeListAgain = await la
  .waitForFunction((id) => window.spare.typeList?.view.category?.id === id, laCategory, { timeout: 15000 })
  .then(() => true, () => false);
check(laTypeListAgain, "and so are its category's types");
await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await la.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
check(await laNamesModel(la, 'wallTypes.key', 'arch-model'), 'and so are the wall types');
await la.keyboard.press('Escape');

// 3b2. One wall's parameters held, another wall selected and its own shown; then the first's come:
// the second's stay shown (core/state.js, readInBackground keeps an answer only while its mark still
// names it). A new opening, so that neither wall's parameters are in hand.
await laOpenPackage(la);
await laOpenModel(la, 'arch-model');
const laOther = await la.evaluate(
  () => [...window.spare.elements.values()].find((piece) => piece.el.kind === 'wall' && piece.el.id !== 'W-101')?.el.id ?? null,
);
check(Boolean(laOther), `a second wall is drawn beside W-101 (${laOther})`);
const laFirst = await laHold(la, '**/models/arch-model/parameters/W-101');
try {
  await la.evaluate(() => select('W-101'));
  await until(async () => laFirst.asked(), (n) => n >= 1, "W-101's parameters are asked for");
  await la.evaluate((id) => select(id), laOther);
  await la.waitForFunction((id) => window.spare.params?.view.element === id, laOther, { timeout: 15000 });
  const answers = await laAnswers(la, 'parameters/W-101');
  laFirst.release();
  await laAnswered(la, 'parameters/W-101', answers);
  const shown = await la.evaluate(() => window.spare.params?.view.element ?? null);
  check(shown === laOther, `W-101's parameters come once ${laOther} is selected and shown, and ${laOther}'s stay shown (${shown})`);
} finally {
  await laFirst.drop();
}
await la.keyboard.press('Escape');

// 3c. A tool's types, read when its palette is drawn and again by the gesture that draws with them,
// both held, and a package opened before they come: neither answer is kept, and nothing is drawn or
// said; back on the Arch model the tool reads them again, its mark naming an opening that is over
// (core/state.js, readInBackground; each tool's types read now). A straight layered wall in
// view takes the curtain wall tool's embedding click, and its click on a wall's face.
const laHostAt = (across = 0.5) =>
  la.evaluate((share) => {
    for (const piece of window.spare.elements.values()) {
      if (piece.el.recipe?.op !== 'wall.layered' || !piece.shape) continue;
      const r = document.querySelector(`g.element[data-id="${piece.el.id}"] .body`)?.getBoundingClientRect();
      if (!r || !r.width || !r.height || Math.max(r.width, r.height) < 4 * Math.min(r.width, r.height)) continue;
      // Along the wall to its middle, and across its thickness to `share` of it (a side of its line).
      const at = r.width > r.height
        ? { x: r.left + r.width / 2, y: r.top + r.height * share }
        : { x: r.left + r.width * share, y: r.top + r.height / 2 };
      if (document.elementFromPoint(at.x, at.y)?.closest('#pv-canvas svg')) return at;
    }
    return null;
  }, across);
const laSketch = async () => {
  for (const [x, y] of [[6000, 5000], [9000, 5000], [9000, 7000], [6000, 5000]]) await laClick(la, x, y);
  await la.keyboard.press('Enter');
};
const laCases = [
  {
    tool: 'wall',
    what: "the wall tool's second click",
    gesture: async () => {
      await laClick(la, 6000, 6000);
      await laClick(la, 9000, 6000);
    },
  },
  { tool: 'ceiling', what: 'a click with the ceiling tool', gesture: () => laClick(la, 3000, 4000) },
  {
    tool: 'curtain',
    mode: 'embed',
    what: 'a click on a wall with the curtain wall tool set to embed',
    gesture: async () => {
      const at = await laHostAt();
      check(Boolean(at), 'a straight layered wall is drawn in view, to embed a curtain wall in');
      await la.mouse.click(at.x, at.y);
    },
  },
  {
    tool: 'curtain',
    mode: 'face',
    what: "a click on a side of a wall with the curtain wall tool set to a wall's face",
    gesture: async () => {
      const at = await laHostAt(0.25);
      check(Boolean(at), 'a straight layered wall is drawn in view, to cover a face of');
      await la.mouse.click(at.x, at.y);
    },
  },
  {
    tool: 'curtain',
    mode: 'draw',
    what: "the curtain wall tool's second click",
    gesture: async () => {
      await laClick(la, 6000, 7000);
      await laClick(la, 9000, 7000);
    },
  },
  { tool: 'floor', what: 'Enter on a closed floor sketch', gesture: laSketch },
  { tool: 'roof', what: 'Enter on a closed roof sketch', gesture: laSketch },
];
await laOpenPackage(la);
for (const { tool, mode, what, gesture } of laCases) {
  const path = `arch-model/${tool}-types`;
  const hold = await laHold(la, `**/models/${path}`);
  try {
    await laOpenModel(la, 'arch-model');
    // As the palette's Place list sets it: the list is drawn only once the types are in.
    if (mode) await la.evaluate((m) => { window.spare.curtainTool.mode = m; }, mode);
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => hold.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${tool} types`);
    await gesture();
    await until(async () => hold.asked(), (n) => n >= 2, `${what} asks for them itself, to draw with`);
    await laOpenPackage(la);
    const before = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    const answers = await laAnswers(la, path);
    hold.release();
    await laAnswered(la, path, answers, 2);
    const after = await la.evaluate(
      (t) => ({
        counter: window.spare.counter,
        toast: document.getElementById('toast-m')?.textContent ?? '',
        kept: window.spare[`${t}Types`]?.key ?? null,
      }),
      tool,
    );
    check(
      after.counter === before.counter && after.toast === before.toast,
      `${what}: its ${tool} types come once a package is open, and nothing is drawn or said (${after.counter - before.counter} edits; it says "${after.toast}")`,
    );
    check(after.kept === null, `and the Arch model's ${tool} types are not kept (${after.kept})`);
  } finally {
    await hold.drop();
  }
  await la.keyboard.press('Escape');
}
await laOpenModel(la, 'arch-model');
await la.evaluate(() => { window.spare.curtainTool.mode = 'draw'; });
for (const tool of ['wall', 'ceiling', 'curtain', 'floor', 'roof']) {
  await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
  check(await laNamesModel(la, `${tool}Types.key`, 'arch-model'), `back on the Arch model, the ${tool} tool reads the model's ${tool} types again and has them`);
  await la.keyboard.press('Escape');
}

// 3c2. The same gestures, but the Arch model opened again (after a package) before their types come:
// what was asked in the earlier opening is not drawn into the new one, though it is the same model
// (each tool's types read now compares the opening, core/open.js's counter, not the model).
for (const { tool, mode, what, gesture } of laCases) {
  const path = `arch-model/${tool}-types`;
  const hold = await laHold(la, `**/models/${path}`);
  try {
    await laOpenModel(la, 'arch-model');
    if (mode) await la.evaluate((m) => { window.spare.curtainTool.mode = m; }, mode);
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => hold.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${tool} types`);
    await gesture();
    await until(async () => hold.asked(), (n) => n >= 2, `${what} asks for them itself, to draw with`);
    await laOpenPackage(la);
    await laOpenModel(la, 'arch-model');
    const before = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    const answers = await laAnswers(la, path);
    const held = hold.asked();
    hold.release();
    await laAnswered(la, path, answers, held);
    const after = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    check(
      after.counter === before.counter && after.toast === before.toast,
      `${what}, the Arch model opened again before its ${tool} types came: nothing is drawn or said in the new opening (${after.counter - before.counter} edits; it says "${after.toast}")`,
    );
  } finally {
    await hold.drop();
  }
  await la.keyboard.press('Escape');
}
await la.evaluate(() => { window.spare.curtainTool.mode = 'draw'; });

// 3c3. A floor's and a roof's sketch, closed but not yet made, and the Arch model left for a package
// and opened again: the sketch is gone, and Enter in the new opening makes nothing of it
// (tools/architecture/floor.js, forgotten with the model; the roof tool draws on the same sketch).
for (const tool of ['floor', 'roof']) {
  await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
  check(await laHasOpen(la, `${tool}Types.key`), `the ${tool} tool has the Arch model's ${tool} types`);
  for (const [x, y] of [[6000, 5000], [9000, 5000], [9000, 7000], [6000, 5000]]) await laClick(la, x, y);
  const ready = await la.locator('#hint').textContent();
  check(ready.includes('Enter to make'), `the ${tool} sketch is closed, ready to be made (the hint says "${ready}")`);
  // The tool stays chosen (choosing it again would drop the sketch itself).
  await laOpenPackage(la);
  await laOpenModel(la, 'arch-model');
  check(await la.evaluate((t) => S.tool === t, tool), `the ${tool} tool is still the one in use`);
  check(await laHasOpen(la, `${tool}Types.key`), `opened again, the ${tool} tool has the Arch model's ${tool} types`);
  // The plan, and with it the hint, is drawn again once the opening is over: until then it is the package's.
  const named = `${tool[0].toUpperCase()}${tool.slice(1)}:`;
  await la.waitForFunction((n) => document.querySelector('#hint')?.textContent.startsWith(n), named, { timeout: 15000 });
  const hint = await la.locator('#hint').textContent();
  check(!hint.includes('Enter to make'), `the ${tool} sketch of the earlier opening is gone (the hint says "${hint}")`);
  await la.evaluate(() => document.activeElement?.blur());
  const before = await la.evaluate(() => window.spare.counter);
  await la.keyboard.press('Enter');
  const after = await la.evaluate(() => window.spare.counter);
  check(after === before, `and Enter makes nothing of it (${after - before} edits)`);
  await la.keyboard.press('Escape');
}

// 3d. The Arch opening's read of its grids, and then of Workshop's parts, each held, and a package
// opened before it comes: nothing more is read of the model left for them (tools/architecture/grid.js,
// tools/workshop/elements.js).
await laOpenPackage(la);
for (const [kind, what] of [['grid', 'its grids'], ['workshop.part', "Workshop's parts"]]) {
  const path = `kind/${kind}`;
  const hold = await laHold(la, `**/models/arch-model/${path}`);
  try {
    await la.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
    await until(async () => hold.asked(), (n) => n >= 1, `the Arch opening asks for ${what}`);
    await laOpenPackage(la);
    const reads = await laReadsNow(la);
    const answers = await laAnswers(la, path);
    hold.release();
    await laAnswered(la, path, answers);
    const more = await laReadsOf(la, reads, 'arch-model');
    check(more.length === 0, `${what} come once a package is open, and nothing more is read of the Arch model for them (${more.join(' ')})`);
  } finally {
    await hold.drop();
  }
}

// 3e. A read that fails frees its mark, so the next use asks again and no tool is left loading: the wall
// types the wall tool reads, and the library the family tool lists, each held and then failed, in a new
// opening; the tool chosen again reads them again and has them (core/state.js, readInBackground;
// tools/architecture/family.js, which reads the library through it). There is no retry of its own.
for (const [tool, path, kept] of [['wall', 'wall-types', 'wallTypes'], ['family', 'families', 'library']]) {
  const fail = await laHoldFirst(la, `**/models/arch-model/${path}`, { status: 404 });
  try {
    await laOpenModel(la, 'arch-model');
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => fail.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${path}`);
    const answers = await laAnswers(la, `arch-model/${path}`);
    fail.release();
    await laAnswered(la, `arch-model/${path}`, answers);
    await la.keyboard.press('Escape');
    await la.click(`#ribbon [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => fail.asked(), (n) => n >= 2, `the read failed, and the ${tool} tool chosen again asks again`);
    check(await laHasOpen(la, `${kept}.key`), `and has them: it is not left loading (${fail.asked()} asks)`);
  } finally {
    await fail.drop();
  }
  await la.keyboard.press('Escape');
}
// The library's read held in one opening, and the Arch model opened again before it comes: the new
// opening reads the library itself, and the earlier answer (changed here to an empty list, so that it
// shows) is not put over it.
const laLibrary = await laHoldFirst(la, '**/models/arch-model/families', { json: () => [] });
try {
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
  await until(async () => laLibrary.asked(), (n) => n >= 1, 'the family tool asks for the library');
  await la.keyboard.press('Escape');
  await laOpenPackage(la);
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-act="dtool"][data-a="architecture:family"]');
  await until(async () => laLibrary.asked(), (n) => n >= 2, 'opened again, the Arch model reads the library itself');
  check(await laHasOpen(la, 'library.key'), 'and has it');
  const answers = await laAnswers(la, 'arch-model/families');
  laLibrary.release();
  await laAnswered(la, 'arch-model/families', answers);
  const now = await la.evaluate(() => window.spare.library?.list.length ?? null);
  check(now > 0 && (await laOfOpen(la, 'library.key')), `the earlier opening's answer comes after, and the library listed stays the new opening's (${now} families)`);
} finally {
  await laLibrary.drop();
}
await la.keyboard.press('Escape');

// 3g. The area schemes the browser lists and the next number the room tool offers, read in one opening
// of the Arch model and held in the next: until the next opening's come, neither is given from the
// earlier one (tools/architecture/area.js, room.js).
// What the room tool and the browser show, read off the page.
const laOffered = () =>
  la.evaluate(() => {
    const browser = document.querySelector('#browser');
    return {
      number: document.querySelector('#pv-side [data-key="room-tool-number"]')?.value ?? null,
      schemes: Boolean(browser?.querySelector('[data-key="new-areaplan-scheme"]')) || Boolean(browser?.textContent.includes('Add an area scheme to make an area plan.')),
    };
  });
await laOpenModel(la, 'arch-model');
await la.click('#ribbon [data-act="dtool"][data-a="architecture:room"]');
const laFirstOffered = await until(laOffered, (now) => now.number && now.schemes, 'the room tool offers the next number, and the browser lists the area schemes');
check(Boolean(laFirstOffered), `in this opening the room tool offers ${laFirstOffered?.number}`);
await la.keyboard.press('Escape');
await laOpenPackage(la);
const laRooms = await laHold(la, '**/models/arch-model/rooms');
const laAreas = await laHold(la, '**/models/arch-model/areas');
try {
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-act="dtool"][data-a="architecture:room"]');
  await until(async () => laRooms.asked(), (n) => n >= 1, 'the room tool asks for the next number again');
  await until(async () => laAreas.asked(), (n) => n >= 1, 'the browser asks for the area schemes again');
  const shown = await laOffered();
  check(shown.number === '', `while the new opening's number is held, the room tool offers none from the earlier one ("${shown.number}")`);
  check(!shown.schemes, "and the browser lists no area schemes of the earlier opening: it waits for the new one's");
} finally {
  await laRooms.drop();
  await laAreas.drop();
}
await la.keyboard.press('Escape');
await la.context().close();

// 4. Anna's move of a wall Ben is working on is turned back, and her page asks for the wall's last
// record; Ben moves the wall before it comes. His move, applied where the wall is, stays: the older
// record that comes after it is not put over it (core/channel.js, turnBack).
// Ben's page holds the wall only once its record, its filling and its shape are in (core/shapes.js,
// loadPiece), and the server's answer to his move (his `pending` emptied) says only that the server
// took it: the entry that says what the move made comes on its own, in either order with that answer
// (the server's socket sends each as it comes). A page still building what it shows has not drawn the
// wall yet when that answer comes: Ben's, which this step moves from Level 2 to Level 1, builds every
// piece of Level 1 again, each in the page on the kernel's run, and read the wall there as absent
// (issue #1522). So his page's fillings of the wall are held here, which makes that order every time,
// and what his page holds of the wall is read once it holds the record his move made.
// Each entry that changes the wall has his page load it (core/channel.js, apply): the draw's, and then
// the move's, whose record his page asks for once it has applied the move, which drops any older load
// of the wall still on its way (noteChange). The wall is drawn once his page has Level 1's listing,
// which so cannot name it: those two are its only loads there, and each asks for its filling in turn.
// The move's filling is let through first, and the drawn wall's only once his page holds the move's
// record: that older load, its shape built, is then dropped, not put over his move (core/shapes.js,
// loadPiece: a load a later change has overtaken). What he holds is read once his page applies no
// entry (`spare.applying`): every load of the wall has ended, built or dropped.
// He draws only once his page has the listing in hand, not just on its way in: a page that reads a
// listing from before the log's head (regeneration behind it) asks the server for the log since
// then (core/shapes.js, loadPieces; core/channel.js, watchSince), and the server sends again every
// entry since then it has sent. Asked after the draw, that would bring the draw's entry a second
// time, and his page, its first load of the wall held at its filling, would load the drawn wall
// again: that load's filling, not his move's, would be the second let through, and his move's held
// (issue #1522). A read is in `spare.asking` once his page has it, and by then it has asked.
const laBenListed = await ben.evaluate(() => window.spare.asking.filter((a) => a.path.startsWith('arch-model/area?level=1&')).length);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await ben.waitForFunction(
  (n) => window.spare.asking.filter((a) => a.path.startsWith('arch-model/area?level=1&')).length > n,
  laBenListed,
  { timeout: 15000 },
);
const laBenFill = await laHold(ben, '**/models/arch-model/filled/LA-W');
try {
  await ben.evaluate(() =>
    window.spare.edit('wall.draw', { element: 'LA-W', type: 'wall-concrete-200', level: '1', start: ['-2000', '-2300'], end: ['1000', '-2300'], height: '2700 mm' }),
  );
  await ben.waitForFunction(() => window.spare.pending.length === 0);
  await anna.waitForFunction(() => window.spare.elements.get('LA-W')?.hash, null, { timeout: 15000 });
  await laBenFill.whenAsked(1, "Ben's page has the drawn wall's record and asks for its filling");
  await ben.evaluate(() => window.spare.edit('element.claim', { element: 'LA-W' }));
  await ben.waitForFunction(() => window.spare.pending.length === 0);
  await anna.waitForFunction(() => window.spare.claims.get('LA-W')?.person === 'ben');
  const laHash = await anna.evaluate(() => window.spare.elements.get('LA-W').hash);
  const laPlaced = await anna.evaluate(() => window.spare.elements.get('LA-W').el.placement);
  const laRecord = await laHold(anna, `**/models/arch-model/record/${laHash}`);
  try {
    await anna.evaluate((p) => window.spare.edit('element.move', { element: 'LA-W', placement: { ...p, y: p.y + 100 } }), laPlaced);
    await until(async () => laRecord.asked(), (n) => n >= 1, "Anna's move is turned back, and her page asks for the wall's last record");
    await ben.evaluate((p) => window.spare.edit('element.move', { element: 'LA-W', placement: { ...p, y: p.y + 500 } }), laPlaced);
    await ben.waitForFunction(() => window.spare.pending.length === 0);
    check(
      await ben.evaluate(() => !window.spare.elements.has('LA-W')),
      "the server has taken Ben's move, and his page, its filling of the wall still held, holds nothing of it yet",
    );
    await laBenFill.whenAsked(2, "Ben's page applies his move, and the load of the record it made asks for the wall's filling");
    laBenFill.letThrough(2);
    // Ben's page holds the record his move made: a record of the wall that is not the one it was drawn as.
    await ben.waitForFunction(
      (drawn) => {
        const hash = window.spare.elements.get('LA-W')?.hash;
        return Boolean(hash) && hash !== drawn;
      },
      laHash,
      { timeout: 15000 },
    );
    const laMoved = await ben.evaluate(() => window.spare.elements.get('LA-W').hash);
    await anna.waitForFunction((hash) => window.spare.elements.get('LA-W')?.hash === hash, laMoved, { timeout: 15000 });
    const answers = await laAnswers(anna, `record/${laHash}`);
    laRecord.release();
    await laAnswered(anna, `record/${laHash}`, answers);
    const now = await anna.evaluate(() => window.spare.elements.get('LA-W').el.placement);
    check(
      now.x === laPlaced.x && now.y === laPlaced.y + 500,
      `the record comes after Ben's move, and Anna's page keeps the wall where he moved it (${JSON.stringify(now)}, from ${JSON.stringify(laPlaced)})`,
    );
    laBenFill.release();
    await ben.waitForFunction(() => !window.spare.applying.get('arch-model')?.size, null, { timeout: 15000 });
    const kept = await ben.evaluate(() => window.spare.elements.get('LA-W')?.hash ?? null);
    check(
      kept === laMoved,
      `and the filling of the wall as he drew it, let through once his page holds his move's record, is dropped when its load ends: his page keeps his move's record (${kept})`,
    );
  } finally {
    await laRecord.drop();
  }
} finally {
  await laBenFill.drop();
}
await ben.evaluate(() => window.spare.edit('element.release', { element: 'LA-W' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);

// 4b. Anna's change of a Workshop part Ben is working on is turned back, and her page asks for the
// part's last record; she opens a package before it comes. The record, when it comes, changes nothing
// there, and Workshop is told of no turned-back change in the package (tools/workshop/elements.js).
const laPart = await anna.evaluate(() => window.spare.workshop.elements().find((el) => el.kind === 'workshop.part') ?? null);
check(Boolean(laPart), `the Arch model holds a Workshop part (${laPart?.id})`);
await ben.evaluate((id) => window.spare.edit('element.claim', { element: id }), laPart.id);
await ben.waitForFunction(() => window.spare.pending.length === 0);
await anna.waitForFunction((id) => window.spare.claims.get(id)?.person === 'ben', laPart.id);
await anna.evaluate(() => {
  const c = window.spare;
  c.laTurnedBack = [];
  c.laStopListening = c.workshop.subscribe((why) => {
    if (why.turnedBack) c.laTurnedBack.push(why.turnedBack);
  });
});
const laPartRecord = await laHold(anna, '**/models/arch-model/record/*');
try {
  await anna.evaluate((part) => window.spare.workshop.set(part.id, part.name, part.recipe), laPart);
  await until(async () => laPartRecord.asked(), (n) => n >= 1, "Anna's change of the part is turned back, and her page asks for its last record");
  await laOpenPackage(anna);
  const path = laPartRecord.path();
  const answers = await laAnswers(anna, path);
  laPartRecord.release();
  await laAnswered(anna, path, answers);
  const told = await anna.evaluate(() => window.spare.laTurnedBack);
  check(told.length === 0, `the record comes once a package is open, and Workshop is told of no turned-back change there (${told.join(' ')})`);
} finally {
  await laPartRecord.drop();
  await anna.evaluate(() => window.spare.laStopListening());
}
await ben.evaluate((id) => window.spare.edit('element.release', { element: id }), laPart.id);
await ben.waitForFunction(() => window.spare.pending.length === 0);
await laOpenModel(anna, 'arch-model');

// 5. Dan between his two hubs. A hub's read held while he goes back to the other; then a project's
// read held the same way; then his model's opening held at its claims while he leaves for the other
// hub: each answer, when it comes, changes nothing of where he is (core/hub.js, core/open.js).
const laDanOn = async (project, model) => {
  const on = await dan
    .waitForFunction(
      ([p, m]) => {
        const c = window.spare;
        if (c.project !== p || !c.data || !c.connected) return false;
        return m === null || (c.model?.id === m && c.warnings !== null && c.warningsSettled());
      },
      [project, model],
      { timeout: 25000 },
    )
    .then(() => true, () => false);
  if (on) return;
  const held = await dan.evaluate(() => ({
    hub: window.spare.hub?.id,
    project: window.spare.project,
    data: Boolean(window.spare.data),
    connected: window.spare.connected,
    model: window.spare.model?.id ?? null,
  }));
  throw new Error(`Dan's page is not on ${project}${model ? `, ${model} open to the end` : ''}: ${JSON.stringify(held)}`);
};
const laDanTo = async (hub) => {
  const before = await laAnswers(dan, `hubs/${hub}`);
  await dan.locator('#stack-hub').selectOption(hub);
  await laAnswered(dan, `hubs/${hub}`, before);
};
const laDanNow = () =>
  dan.evaluate(() => ({
    hub: window.spare.hub?.name,
    project: window.spare.project,
    data: window.spare.data?.project.name,
    shown: document.getElementById('stack-project').textContent,
    model: window.spare.model?.id ?? null,
    claims: window.spare.claims.size,
    connection: window.spare.socket === window.spare.laSocket,
  }));
const laKeepSocket = () => dan.evaluate(() => { window.spare.laSocket = window.spare.socket; });
// Section 4 left Dan on the package he took: his own model first.
await dan.locator('[data-act="stackmodel"][data-model="structure-model"]').click();
await laDanOn('example-1-bridged', 'structure-model');

const laHub = await laHold(dan, '**/api/hubs/company-1');
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laHub.asked(), (n) => n >= 1, "Dan's switch to Company 1 asks for the hub");
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'hubs/company-1');
  laHub.release();
  await laAnswered(dan, 'hubs/company-1', answers);
  const now = await laDanNow();
  check(
    now.hub === 'Company 2' && now.project === 'example-1-bridged' && now.model === 'structure-model' && now.connection,
    `Company 1's answer comes once Dan is back in Company 2, and he stays there, in his model, on the same connection (${JSON.stringify(now)})`,
  );
} finally {
  await laHub.drop();
}

const laProject = await laHold(dan, '**/api/projects/example-1');
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laProject.asked(), (n) => n >= 1, "Dan's switch to Company 1 opens its project, and asks for it");
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'projects/example-1');
  laProject.release();
  await laAnswered(dan, 'projects/example-1', answers);
  const now = await laDanNow();
  check(
    now.project === 'example-1-bridged' && now.data === 'Example model 1 (bridged)' && now.shown === now.data,
    `Example model 1's answer comes once Dan is back in his own project, and it is not taken as his project's (${JSON.stringify(now)})`,
  );
  check(now.model === 'structure-model' && now.connection, 'and his model stays open, on the same connection: the project is not opened again');
} finally {
  await laProject.drop();
}

// His model's opening held at its claims while he leaves for Company 1. The model holds a claim of his,
// set up here, so that its claims, if kept, would show; and by the time they come he has gone on to
// the project's files, so that the overtaken opening, if it went on, would take him back to the plan
// (core/hub.js, openProject once its model has opened).
const laClaimed = await dan.evaluate(() => [...window.spare.elements.keys()].sort()[0] ?? null);
check(Boolean(laClaimed), `Dan's model has an element for him to claim (${laClaimed})`);
await dan.evaluate((id) => window.spare.edit('element.claim', { element: id }), laClaimed);
await dan.waitForFunction(() => window.spare.pending.length === 0);
await dan.waitForFunction((id) => window.spare.claims.get(id)?.person === 'dan', laClaimed);
await laDanTo('company-1');
await laDanOn('example-1', null);
const laClaims = await laHold(dan, '**/models/structure-model/claims');
try {
  await dan.locator('#stack-hub').selectOption('company-2');
  await until(async () => laClaims.asked(), (n) => n >= 1, "Dan's model, opening in Company 2, asks for its claims");
  await laDanTo('company-1');
  await laDanOn('example-1', null);
  await dan.evaluate(() => go('files'));
  await dan.waitForFunction(() => S.screen === 'files');
  const answers = await laAnswers(dan, 'structure-model/claims');
  laClaims.release();
  await laAnswered(dan, 'structure-model/claims', answers);
  const now = await laDanNow();
  check(
    now.project === 'example-1' && now.model === null && now.claims === 0,
    `his model's claims come once he is in Company 1, and the opening they were for goes no further (${JSON.stringify(now)})`,
  );
  const shown = await dan.evaluate(() => ({ screen: S.screen, hash: location.hash }));
  check(shown.hash === '#files', `and he stays on the project's files, not taken back to the plan (${JSON.stringify(shown)})`);
} finally {
  await laClaims.drop();
}

// His project's read held while he goes to Company 1 and back, so that the same project is opened again.
// The first read's answer (changed here, so that it shows if taken) comes last and is not taken: it was
// asked for an opening that is over (core/hub.js, refreshProject).
const laAgain = await laHoldFirst(dan, '**/api/projects/example-1-bridged', {
  json: (data) => ({ ...data, project: { ...data.project, name: 'An answer for an opening that is over' } }),
});
try {
  await dan.locator('#stack-hub').selectOption('company-2');
  await until(async () => laAgain.asked(), (n) => n >= 1, "Dan's switch to Company 2 opens his project, and asks for it");
  await laDanTo('company-1');
  await laDanOn('example-1', null);
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'projects/example-1-bridged');
  laAgain.release();
  await laAnswered(dan, 'projects/example-1-bridged', answers);
  const now = await laDanNow();
  check(
    now.data === 'Example model 1 (bridged)' && now.shown === now.data && now.model === 'structure-model' && now.connection,
    `the first opening's answer comes once he has opened his project again, and is not taken (${JSON.stringify(now)})`,
  );
} finally {
  await laAgain.drop();
}

// A project's read held while he goes to a hub with no projects (Company 2's answer changed here to list
// none: no one in the seed has such a hub). The project's answer, when it comes, opens nothing: the page
// holds no project, no connection and no model (core/hub.js, closing a project moves its openings on).
const laPending = await laHold(dan, '**/api/projects/example-1');
const laNoProjects = async (route) => {
  const response = await route.fetch();
  const hub = await response.json();
  await route.fulfill({ status: response.status(), json: { ...hub, projects: [] } }); // not the server's headers: its length is not theirs
};
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laPending.asked(), (n) => n >= 1, "Dan's switch to Company 1 opens its project, and asks for it");
  await dan.route('**/api/hubs/company-2', laNoProjects);
  await laDanTo('company-2');
  await dan.waitForFunction(() => window.spare.hub?.id === 'company-2' && window.spare.project === null);
  const answers = await laAnswers(dan, 'projects/example-1');
  laPending.release();
  await laAnswered(dan, 'projects/example-1', answers);
  const now = await dan.evaluate(() => ({
    hub: window.spare.hub?.name,
    project: window.spare.project,
    data: Boolean(window.spare.data),
    socket: Boolean(window.spare.socket),
    model: window.spare.model?.id ?? null,
  }));
  check(
    now.hub === 'Company 2' && now.project === null && !now.data && !now.socket && now.model === null,
    `Example model 1's answer comes once Dan is in a hub with no projects, and opens nothing there (${JSON.stringify(now)})`,
  );
} finally {
  await dan.unroute('**/api/hubs/company-2', laNoProjects);
  await laPending.drop();
}
await laDanTo('company-1');
await laDanOn('example-1', null);
await laDanTo('company-2');
await laDanOn('example-1-bridged', 'structure-model');
pass('and back in Company 2 his model opens to the end');
await dan.evaluate((id) => window.spare.edit('element.release', { element: id }), laClaimed);
await dan.waitForFunction(() => window.spare.pending.length === 0);
}

console.log('\n   The 3D view leaves out what the camera cannot see');
// Covers: app/core/view3d/blocks.js app/core/view3d/steps/ app/core/view3d/store.js app/core/view3d/measure.js
//   app/core/viewport3d.js app/core/registry.js app/view3d.js
// Before each frame the 3D view leaves out of the draw every 40 m block of the model wholly outside what
// the camera sees (piece A128, core/view3d/blocks.js and steps/cells.js), and the picture stays the same.
// Ben draws walls far from the rest of the model, 300 m along x and 300 m along y on Level 1: one 10 m
// ahead of where Anna will stand, one 40 m behind her, one 60 m to each side, and one 100 m long across
// the view 25 m behind her, whose ball (the only test the library makes of each item) reaches past her
// into the view though nothing of it can be seen. Anna stands there at eye height looking along x, then
// turned round. Her frames are drawn with the step and with it swapped for one that leaves nothing out:
// the same pixels, and fewer items and triangles drawn with it. A step that fails leaves nothing out.
{
const vc = await signIn('anna');
const vcErrors = [];
vc.on('console', (message) => {
  if (message.type() === 'error' && /3D view/.test(message.text())) vcErrors.push(message.text());
});
const vcWalls = {
  'VC-AHEAD': [['310000', '298000'], ['310000', '302000']],
  'VC-BEHIND': [['260000', '298000'], ['260000', '302000']],
  'VC-LONG': [['275000', '250000'], ['275000', '350000']],
  'VC-SIDE-1': [['300000', '360000'], ['304000', '360000']],
  'VC-SIDE-2': [['300000', '240000'], ['304000', '240000']],
};
const vcIds = Object.keys(vcWalls);
const vcModels = [await vc.evaluate(() => window.spare.model?.id), await ben.evaluate(() => window.spare.model?.id)];
check(vcModels[0] && vcModels[0] === vcModels[1], `Anna's new page opens the model Ben has open (${vcModels.join(', ')})`);
await vc.click('#browser [data-act="go"][data-a="3d"]');
await vc.waitForSelector('#iso-canvas canvas');
await vc.waitForFunction(() => {
  const model = window.spare.three?.stats().feeders.model;
  return model?.settled && model.done !== null && model.elements > 0;
}, null, { timeout: 90000 });
// She turns the wheel over the view: it is hers now, so the view never fits the model by itself again and
// the camera stays where this section puts it.
await vc.locator('#iso-canvas canvas').hover();
await vc.mouse.wheel(0, -100);
await ben.evaluate((walls) => {
  for (const [element, [start, end]] of Object.entries(walls)) {
    window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level: '1', start, end, height: '2700 mm' });
  }
}, vcWalls);
await vc.waitForFunction((ids) => ids.every((id) => window.spare.three.store.has(id)), vcIds, { timeout: 30000 });
await ben.waitForFunction(() => window.spare.pending.length === 0);
// Nothing more comes for her view (the server's builds of the walls included): no feed for two seconds.
let vcFeeds = -1;
for (let tries = 0; tries < 30; tries += 1) {
  const now = await vc.evaluate(() => window.spare.three.stats().feeds);
  if (now === vcFeeds) break;
  vcFeeds = now;
  await vc.waitForTimeout(2000);
}

// A frame drawn after `act(arg)` (in Anna's page), once the view has stopped drawing, and what it drew:
// which walls are drawn (and W-101, of the rest of the model), what the view says of its blocks, the
// triangles the renderer counted, and the items the library listed for the batches the renderer drew
// (its own count of each batch's list). The canvas as her screen shows it is kept in her page, decoded,
// under `name`.
const vcFrame = async (name, act, arg) => {
  const before = await vc.evaluate(() => window.spare.three.stats().frames);
  await vc.evaluate(act, arg);
  await vc.waitForFunction((frames) => window.spare.three.stats().frames > frames, before);
  let frames = await vc.evaluate(() => window.spare.three.stats().frames);
  for (let tries = 0; tries < 50; tries += 1) {
    await vc.waitForTimeout(300);
    const now = await vc.evaluate(() => window.spare.three.stats().frames);
    if (now === frames) break;
    frames = now;
  }
  await vc.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await vc.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return vc.evaluate(async ({ name, data, ids }) => {
    const THREE = await import('three');
    const { camera, store } = window.spare.three;
    const stats = window.spare.three.stats();
    const frustum = new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
    let items = 0;
    for (const mesh of store.group.children) {
      if (mesh.visible && (!mesh.frustumCulled || frustum.intersectsObject(mesh))) items += mesh._multiDrawCount;
    }
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    window.__vcPixels ??= {};
    window.__vcPixels[name] = context.getImageData(0, 0, flat.width, flat.height);
    const drawnOf = (id) => store.slots(id).every((slot) => slot.mesh.getVisibleAt(slot.instance));
    return { items, triangles: stats.drawn.triangles, cells: stats.cells, shown: Object.fromEntries(ids.map((id) => [id, drawnOf(id)])) };
  }, { name, data: png, ids: [...vcIds, 'W-101'] });
};
// How many pixels of two frames differ, and whether the first has a wall in the middle of the view (its
// middle pixel apart from its background, inside its corner).
const vcApart = (one, two) =>
  vc.evaluate(({ one, two }) => {
    const a = window.__vcPixels[one];
    const b = window.__vcPixels[two];
    let differ = 0;
    for (let i = 0; i < a.data.length; i += 4) {
      if (a.data[i] !== b.data[i] || a.data[i + 1] !== b.data[i + 1] || a.data[i + 2] !== b.data[i + 2]) differ += 1;
    }
    const ref = (4 * a.width + 4) * 4;
    const middle = (Math.floor(a.height / 2) * a.width + Math.floor(a.width / 2)) * 4;
    const apart = [0, 1, 2].reduce((sum, k) => sum + Math.abs(a.data[middle + k] - a.data[ref + k]), 0) > 24;
    return { differ, pixels: a.width * a.height, wall: apart, sizes: a.data.length === b.data.length };
  }, { one, two });
// Anna stands 1.6 m above Level 1 at 300 m, 300 m and looks along x (`toward` 1) or back along it (-1).
const vcStand = async (toward) => {
  const THREE = await import('three');
  const { camera, store } = window.spare.three;
  const slot = store.slots('VC-AHEAD')[0];
  const box = new THREE.Box3();
  slot.mesh.getBoundingBoxAt(slot.geometry, box);
  const matrix = new THREE.Matrix4();
  slot.mesh.getMatrixAt(slot.instance, matrix);
  box.applyMatrix4(matrix);
  const eye = box.min.y + store.group.position.y + 1600;
  camera.position.set(300000, eye, 300000);
  camera.lookAt(300000 + toward * 1000, eye, 300000);
  window.spare.three.update();
};
// The cells step swapped for one that leaves nothing out (`all` true), or put back.
const vcSwap = async (all) => {
  const { entries, register } = await import('/core/registry.js');
  if (!window.__vcStep) {
    const cells = entries('steps3d').find((step) => step.id === 'cells');
    window.__vcStep = { id: cells.id, order: cells.order, step: cells.step };
  }
  register.steps3d(all ? { ...window.__vcStep, step: ({ store }) => store.cull(null) } : window.__vcStep);
  window.spare.three.update();
};

const vcCells = await vcFrame('cells', vcStand, 1);
const vcLeftOut = vcIds.filter((id) => id !== 'VC-AHEAD');
check(
  vcCells.shown['VC-AHEAD'] && vcLeftOut.every((id) => !vcCells.shown[id]) && !vcCells.shown['W-101'],
  `standing at 300 m, 300 m looking along x, Anna's view draws the wall ahead and leaves out the walls behind and beside her and the rest of the model, W-101 with it (${JSON.stringify(vcCells.shown)})`,
);
check(
  vcCells.cells.hidden > 0 && vcCells.cells.slots_hidden >= vcLeftOut.length + 1 && vcCells.cells.culls > 0,
  `the view says ${vcCells.cells.hidden} of its ${vcCells.cells.blocks} blocks and ${vcCells.cells.slots_hidden} of its ${vcCells.cells.slots} slots are left out`,
);
// The library's own test of each item keeps the long wall behind her: its ball reaches into the view.
const vcBall = await vc.evaluate(async () => {
  const THREE = await import('three');
  const { camera, store } = window.spare.three;
  return store.slots('VC-LONG').some((slot) => {
    const seen = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(slot.mesh.matrixWorld);
    const matrix = new THREE.Matrix4();
    slot.mesh.getMatrixAt(slot.instance, matrix);
    const ball = slot.mesh.getBoundingSphereAt(slot.geometry, new THREE.Sphere()).applyMatrix4(matrix);
    return new THREE.Frustum().setFromProjectionMatrix(seen).intersectsSphere(ball);
  });
});
check(vcBall, "the library's own test of each item would draw the long wall behind her: its ball reaches into the view");

// The same frame with the step swapped for one that leaves nothing out, then put back.
const vcAll = await vcFrame('all', vcSwap, true);
check(vcAll.cells.slots_hidden === 0 && Object.values(vcAll.shown).every(Boolean), 'with a step that leaves nothing out, every wall is drawn');
const vcSame = await vcApart('cells', 'all');
check(vcSame.wall && vcSame.sizes && vcSame.differ === 0, `and the picture is the same, pixel for pixel: ${vcSame.differ} of ${vcSame.pixels} pixels differ, the wall ahead in the middle of both`);
check(
  vcCells.items < vcAll.items && vcCells.triangles < vcAll.triangles,
  `with the step fewer are drawn: ${vcCells.items} items and ${vcCells.triangles} triangles, against ${vcAll.items} and ${vcAll.triangles} without it`,
);
const vcBack = await vcFrame('back', vcSwap, false);
check(
  JSON.stringify(vcBack.shown) === JSON.stringify(vcCells.shown) && (await vcApart('cells', 'back')).differ === 0 && vcBack.items === vcCells.items,
  'with the step back, the same walls are left out and the picture is the same',
);

// Turned round, she sees what was behind her, and what was ahead is left out; the picture is the same.
const vcTurned = await vcFrame('turned', vcStand, -1);
check(
  vcTurned.shown['VC-BEHIND'] && vcTurned.shown['VC-LONG'] && !vcTurned.shown['VC-AHEAD'] && !vcTurned.shown['VC-SIDE-1'] && !vcTurned.shown['VC-SIDE-2'],
  `turned round, the walls that were behind her are drawn and the one ahead is left out (${JSON.stringify(vcTurned.shown)})`,
);
await vcFrame('turned-all', vcSwap, true);
const vcTurnedSame = await vcApart('turned', 'turned-all');
check(vcTurnedSame.wall && vcTurnedSame.differ === 0, `and that picture is the same with a step that leaves nothing out (${vcTurnedSame.differ} pixels differ)`);
const vcTurnedBack = await vcFrame('turned-back', vcSwap, false);
check(vcErrors.length === 0 && vcTurnedBack.cells.slots_hidden === vcTurned.cells.slots_hidden, `with the step back the same are left out, and the view reported nothing wrong (${vcErrors.join('; ')})`);
// A step that fails leaves nothing out: the frame is drawn whole, the same picture, and the view says why.
const vcFailed = await vcFrame('failed', async () => {
  const { register } = await import('/core/registry.js');
  register.steps3d({ id: 'vc-fails', order: 20, step: () => { throw new Error('a step that fails'); } });
  window.spare.three.update();
});
check(
  vcFailed.cells.slots_hidden === 0 && Object.values(vcFailed.shown).every(Boolean) && (await vcApart('turned', 'failed')).differ === 0,
  'a step after the cells step that fails leaves nothing out: every wall is drawn, and the picture is the same',
);
check(vcErrors.length > 0 && vcErrors.every((error) => /could not leave out what the camera cannot see: Error: a step that fails/.test(error)), `and the view says why (${vcErrors[0]})`);

await ben.evaluate((ids) => {
  for (const element of ids) window.spare.edit('element.delete', { element });
}, vcIds);
await vc.waitForFunction((ids) => ids.every((id) => !window.spare.three.store.has(id)), vcIds, { timeout: 30000 });
pass('Ben deletes the walls, and they leave her view');
await vc.context().close();
}

console.log('\n   Sloped glazing and curtain systems');
// Covers: app/tools/architecture/curtain.js app/tools/architecture/glazing.js app/tools/architecture/roof.js crates/construct-curtain/ crates/construct-roofs/ crates/construct-api/src/cloud/curtains.rs crates/construct-api/src/cloud/roofs.rs crates/construct-api/src/cloud/levels.rs crates/construct-api/src/cloud/walls.rs crates/construct-api/src/cloud/modify.rs crates/construct-api/src/cloud/hosting.rs crates/construct-regen/src/glazing.rs crates/construct-regen/src/roofs.rs crates/construct-regen/src/roof_plan.rs crates/construct-regen/src/hosting.rs crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/stand_in.rs crates/construct-regen/src/kernel/roof.rs
// Anna has the server make the default sloped glazing types from the roof tool's palette, chooses
// one as the roof's type and sketches a lean-to 3.6 m by 2.4 m rising at 3 in 4 from its first edge,
// in a clear part of the plan of a level of her own (the glazing deck, 60 m up, which she makes and
// both pages show, so its plan is clear ground whatever the sections before drew). Ben sees its grid drawn over it in the plan from the lines the server
// gave, and its panels and mullions as the parts of his page's own build of it, which the 3D view
// draws; the server counts them. Ben picks it and changes its type's bars from every 1.2 m to every
// 2 m: both pages draw the new grid and build the new panels, and the server counts them; his undo
// puts the 1.2 m bars back in both. His page's read of the types made after his change is held
// past a newer one and dropped when it comes, and a read that fails is asked again. Then Anna draws
// a wall below it and covers the face she clicks with a curtain system of the Storefront type, in
// the curtain tool's "On a wall's face" mode: both pages draw its three panels on that face, and her
// undo and redo take it away and bring it back in both. Every body either page built is the
// server's. Last, a click on a wall's face whose curtain types come only after Anna has opened
// another model sends nothing. Nobody changes what the other touched in the last 30 s without the
// other letting go first.
const sgHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await sgHome(anna);
await sgHome(ben);
const sgLevel = { level: 'SG-L', name: 'Glazing deck', elevation: '60000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), sgLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === sgLevel.level), 'the glazing deck level is made');
// A page shows the glazing deck's plan from the levels dialog, then goes back to the Architecture tab.
const sgShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${sgLevel.level}"]`).click();
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, sgLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, sgLevel.level);
  await page.waitForSelector('#pv-canvas svg');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await sgShowLevel(anna);
await sgShowLevel(ben);
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:roof"]');
const sgTypeField = '#pv-side select[data-key="roof-type"]';
await anna.waitForSelector(sgTypeField);
await anna.waitForSelector('#pv-side [data-glazing-tool]');
if ((await anna.locator('#pv-side [data-glazing-tool="none"]').count()) > 0) {
  await anna.click('#pv-side [data-act="stackglazingdefaults"]');
}
await anna.waitForSelector(`${sgTypeField} option[value="glazing-1200"]`, { state: 'attached' });
const sgTypes = await asAnna('roof-types');
const sgGlazing = sgTypes.types.find((t) => t.id === 'glazing-1200');
check(
  sgGlazing?.glazing?.vertical?.spacing === '1200 mm' && sgGlazing.glazing.horizontal.spacing === '1500 mm',
  'the roof tool has the server make the default sloped glazing type through the log, a roof type with its grid',
);
await anna.locator(sgTypeField).selectOption({ value: 'glazing-1200' });
await anna.locator('#pv-side select[data-key="roof-form"]').selectOption('mono');
await anna.waitForSelector('#pv-side input[data-key="roof-pitch"]');
await anna.locator('#pv-side input[data-key="roof-pitch"]').fill('3:4');
await anna.locator('#pv-side input[data-key="roof-pitch"]').press('Enter');
await anna.locator('#pv-side input[data-key="roof-eaves"]').fill('1');
await anna.locator('#pv-side input[data-key="roof-eaves"]').press('Enter');
await anna.locator('#pv-side input[data-key="roof-overhang"]').fill('0 mm');
await anna.locator('#pv-side input[data-key="roof-overhang"]').press('Enter');
const sgKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
// A clear place in the part of the plan the pane shows, in model millimetres: the first spot, from
// the top left, where a `w` by `d` rectangle and a margin round it meet nothing the plan draws.
const sgClear = (page, w, d) =>
  page.evaluate(([width, depth]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const pane = document.querySelector('#pv-canvas').getBoundingClientRect();
    const back = svg.getScreenCTM().inverse();
    const at = (x, y) => {
      const p = svg.createSVGPoint();
      p.x = x;
      p.y = y;
      return p.matrixTransform(back);
    };
    const [a, b] = [at(pane.left, pane.top), at(pane.right, pane.bottom)];
    const shown = [Math.min(a.x, b.x), Math.min(a.y, b.y), Math.max(a.x, b.x), Math.max(a.y, b.y)];
    const taken = [...svg.querySelectorAll('g.element, g[data-id], g.glazing-grid')].map((g) => {
      const box = g.getBBox();
      return [box.x, box.y, box.x + box.width, box.y + box.height];
    });
    const margin = 400;
    const step = 100;
    for (let y = Math.ceil((shown[1] + 600) / step) * step; y + depth + 600 <= shown[3]; y += step) {
      for (let x = Math.ceil((shown[0] + 600) / step) * step; x + width + 600 <= shown[2]; x += step) {
        const clear = taken.every(
          ([x0, y0, x1, y1]) => x1 < x - margin || x0 > x + width + margin || y1 < y - margin || y0 > y + depth + margin,
        );
        if (clear) return { at: [x, y], shown: shown.map(Math.round) };
      }
    }
    return { at: null, shown: shown.map(Math.round) };
  }, [w, d]);
const sgSpot = await sgClear(anna, 3600, 2400);
console.log(`      the plan shows x ${sgSpot.shown[0]} to ${sgSpot.shown[2]} and y ${sgSpot.shown[1]} to ${sgSpot.shown[3]} mm; a clear place for the glazing: ${JSON.stringify(sgSpot.at)}`);
check(sgSpot.at !== null, 'the plan has a clear place for a lean-to 3.6 m by 2.4 m');
const [sgX, sgY] = sgSpot.at;
const sgFootprint = [[sgX, sgY + 2400], [sgX + 3600, sgY + 2400], [sgX + 3600, sgY], [sgX, sgY]];
for (const [x, y] of [...sgFootprint, sgFootprint[0]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
try {
  await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]', { timeout: 10000 });
} catch (error) {
  const side = await anna.evaluate(() => document.querySelector('#pv-side')?.innerText.slice(0, 600));
  console.log(`      the sketch did not close; the tool is ${await anna.evaluate(() => S.tool)}; the palette reads: ${JSON.stringify(side)}`);
  throw error;
}
await anna.keyboard.press('Enter');
const sgOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'roof' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(sgOf, sgKnown);
const sgId = await ben.evaluate(sgOf, sgKnown);
await anna.keyboard.press('Escape');
const sgRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, sgId);
check(
  sgRecord.props['@type'] === 'glazing-1200' && sgRecord.recipe.op === 'roof' && sgRecord.recipe.args.edges.filter((e) => e.pitch).length === 1,
  "Anna's sloped glazing is in Ben's browser: a roof of the sloped glazing type, rising from one edge",
);
check(sgRecord.props['@level'] === sgLevel.level, 'and it stands on the glazing deck, the level whose plan Anna sketched it in');
// The grid the server laid out on the lean-to 3.6 m by 2.4 m in plan (3 m up its slope): bars every
// 1.2 m from the middle (three of them) and a transom 1.5 m up the slope: 4 by 2 panels, and 14
// mullions (6 bars, 4 transoms, the 4 edges).
const sgPanels = async () => Number.parseInt((await asAnna(`parameters/${sgId}`)).parameters.find((p) => p.id === 'curtain.panels')?.shown, 10);
// The server's count once it has regenerated the roof, read every 200 ms for up to a minute (a
// roof of panels is rebuilt on a loaded machine too); a count that never comes says what the
// pages said.
const sgCount = async (want, label) => {
  for (let tries = 0; tries < 300; tries += 1) {
    if ((await sgPanels()) === want) return;
    await ben.waitForTimeout(200);
  }
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const said = await page.evaluate(() => [document.getElementById('toast-m')?.textContent, document.querySelector('#pv-side [data-problem="glazing-edit"]')?.textContent]);
    console.log(`      ${name}'s page said: ${JSON.stringify(said)}`);
  }
  throw new Error(`FAILED: ${label}`);
};
// A page sends a change of the grid only from the types as the server listed them since the last
// change to any type (glazing.js); Ben changes it once his page holds that listing.
const sgListed = (page) =>
  page.waitForFunction(() => window.spare.glazingTypes?.key === `${window.spare.model?.id}/${window.spare.paramsEpoch}`);
const sgLines = ([id, count]) => document.querySelectorAll(`g.glazing-grid[data-glazing="${id}"] line.glazing-line`).length === count;
const sgParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
await sgCount(8, 'the server counts eight panels in the sloped glazing');
for (const page of [anna, ben]) {
  await page.waitForFunction(sgLines, [sgId, 4]);
  await page.waitForFunction(sgParts, [sgId, 8, 14]);
}
pass('both browsers draw its four grid lines over it in the plan, and build its 8 panels and 14 mullions as parts of its shape');
await shot(ben, 'ben-sloped-glazing');
// Ben's 3D view draws it: his page's own build, every one of its 22 parts (8 panels, 14 mullions)
// held in the 3D view's store.
await ben.click('#browser [data-act="go"][data-a="3d"]');
await ben.waitForSelector('#iso-canvas canvas');
await ben.waitForFunction((id) => {
  const store = window.spare.three?.store;
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  const held = store?.has(id) ? store.slots(id).flatMap((slot) => slot.parts).sort((a, b) => a - b) : [];
  return parts.length === 22 && held.length === parts.length && held.every((part, n) => part === n);
}, sgId);
await shot(ben, 'ben-sloped-glazing-3d');
pass('and Ben opens the 3D view: it holds the sloped glazing, every one of its 8 panels and 14 mullions');
await sgShowLevel(ben);
await ben.waitForFunction(sgLines, [sgId, 4]);

// Ben picks it and changes its type's bars to every 2 m: one bar on the middle, 2 by 2 panels.
const sgPick = async (page) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, sgId);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector('#pv-side [data-glazing-grid="glazing-1200"]');
};
// The roof and its type were Anna's edits, so they are hers for 30 s and the server would turn Ben
// away ("Anna is working on this"): she lets go of the roof the way a person does, picking it and
// clicking off it, and Ben waits until his page holds it as hers no longer and her claim on the type
// she made has run out (a claim runs out by itself, with no word of it).
await sgPick(anna);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => window.spare.claims.get(id)?.person !== 'anna', sgId);
await ben.waitForFunction(
  (id) => {
    const claim = window.spare.claims.get(id);
    return claim?.person !== 'anna' || claim.until_ms + 1000 < Date.now();
  },
  'glazing-1200',
  { timeout: 60000 },
);
await sgPick(ben);
check(
  (await ben.locator('#pv-side input[data-key="glazing-vertical"]').inputValue()) === '1200 mm' &&
    (await ben.locator('#pv-side [data-glazing-lines]').textContent()) === '4',
  "Ben's palette shows the type's grid, bars every 1200 mm, and the four lines the server laid out",
);
await sgListed(ben);
// Ben's page reads the roof types again after each change to a type. Its reads go through a hand
// here: the one the test names next is held until let go, or answered "not found". Each answer
// is kept, and the hand is taken away only once they have all gone (Playwright answers a read
// still in the hand itself when the hand is taken away, and refuses the hand's own after that).
const sgReads = { next: null, held: [], going: [] };
const sgRoute = (route) => {
  const how = sgReads.next;
  sgReads.next = null;
  const going =
    how === 'fail'
      ? route.fulfill({ status: 404, contentType: 'application/json', body: JSON.stringify({ error: 'Not found.' }) })
      : (how === 'hold' ? new Promise((done) => sgReads.held.push(done)) : Promise.resolve()).then(() => route.continue());
  sgReads.going.push(going);
  return going;
};
// How many reads of the roof types Ben's page has had answered (api() notes each as it comes).
const sgTypesRead = () => ben.evaluate(() => window.spare.asking.filter((a) => a.path.endsWith('/roof-types')).length);
const sgTypesReadPast = (n) => ben.waitForFunction((was) => window.spare.asking.filter((a) => a.path.endsWith('/roof-types')).length > was, n);
await ben.route('**/roof-types', sgRoute);
try {
  sgReads.next = 'hold';
  await ben.locator('#pv-side input[data-key="glazing-vertical"]').fill('2000 mm');
  await ben.locator('#pv-side input[data-key="glazing-vertical"]').press('Enter');
  await sgCount(4, 'the server counts four panels once Ben has changed the bars to every 2 m');
  for (const page of [anna, ben]) {
    await page.waitForFunction(sgLines, [sgId, 2]);
    await page.waitForFunction(sgParts, [sgId, 4, 8]);
  }
  pass('Ben changes the bars to every 2 m: both browsers draw two grid lines and build four panels and eight mullions');
  await until(async () => sgReads.held.length, (n) => n === 1, "Ben's page reads the roof types again after his change, and that read is held");
  await shot(anna, 'anna-sloped-glazing-2m');
  await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await ben.click('#qat [data-act="stackundo"]');
  await sgCount(8, "the server counts eight panels again once Ben's undo has put the 1.2 m bars back");
  for (const page of [anna, ben]) {
    await page.waitForFunction(sgLines, [sgId, 4]);
    await page.waitForFunction(sgParts, [sgId, 8, 14]);
  }
  pass("Ben's undo puts the 1.2 m bars back, in both browsers");
  // His undo changed the types again, so picking the roof reads them again: that read fails, and
  // the next pick reads them once more.
  sgReads.next = 'fail';
  const sgFailedAt = await sgTypesRead();
  await sgPick(ben);
  await sgTypesReadPast(sgFailedAt);
  check(sgReads.next === null, "Ben picks the roof again and his page's read of the roof types fails");
  await sgPick(ben);
  await until(
    () => ben.evaluate(() => window.spare.glazingTypes?.key === `${window.spare.model?.id}/${window.spare.paramsEpoch}`),
    (listed) => listed,
    'his next pick reads them again: his page holds the roof types as they are since his undo',
  );
  pass('his next pick reads them again: his page holds the roof types as they are since his undo');
  // The read held since his change comes now, older than the one his page holds: it is dropped.
  const sgHeldAt = await sgTypesRead();
  for (const done of sgReads.held.splice(0)) done();
  await sgTypesReadPast(sgHeldAt);
  check(
    await ben.evaluate(() => window.spare.glazingTypes?.key === `${window.spare.model?.id}/${window.spare.paramsEpoch}`),
    'and the read held since his change, answered last, is dropped: his page still holds the roof types as they are now',
  );
} finally {
  for (const done of sgReads.held.splice(0)) done();
  await Promise.allSettled(sgReads.going);
  await ben.unroute('**/roof-types', sgRoute);
}
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A wall below the glazing, and a curtain system of the Storefront type on its face.
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const sgWallKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const sgWallSpot = await sgClear(anna, 3600, 600);
check(sgWallSpot.at !== null, 'the plan has a clear place for a wall 3.6 m long');
const sgWallY = sgWallSpot.at[1] + 300;
for (const [x, y] of [[sgWallSpot.at[0], sgWallY], [sgWallSpot.at[0] + 3600, sgWallY]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
}
const sgWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(sgWallOf, sgWallKnown);
const sgWall = await ben.evaluate(sgWallOf, sgWallKnown);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:curtain"]');
await anna.waitForSelector('#pv-side select[data-key="curtain-mode"]');
await anna.locator('#pv-side select[data-key="curtain-mode"]').selectOption('face');
await anna.waitForSelector('#pv-side [data-curtain-tool="face"]');
await anna.locator('#pv-side select[data-key="curtain-type"]').selectOption({ label: 'Storefront' });
const sgWallBox = await box(anna, sgWall);
const sgSystemKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
// Anna clicks the wall a quarter of its thickness in from its face at the top of the plan: that face.
await anna.mouse.click(sgWallBox.x + sgWallBox.width / 2, sgWallBox.y + sgWallBox.height / 4);
const sgSystemOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'curtain' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(sgSystemOf, sgSystemKnown);
const sgSystem = await ben.evaluate(sgSystemOf, sgSystemKnown);
await anna.keyboard.press('Escape');
const sgSystemRecord = await ben.evaluate((id) => window.spare.elements.get(id).el, sgSystem);
check(
  sgSystemRecord.recipe.args.system === 'face' &&
    sgSystemRecord.references[0]?.kind === 'face' &&
    sgSystemRecord.references[0].element === sgWall &&
    sgSystemRecord.props['@type'] === 'curtain-storefront' &&
    sgSystemRecord.props['@level'] === sgLevel.level,
  "Anna's curtain system is in Ben's browser: on a named face of her wall, of the Storefront type, on its wall's level",
);
// The Storefront's fewest equal panels none wider than 1.2 m, along the 3.6 m face: three.
const sgSystemParts = ([id, count]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part[data-function="panel.glazed"]`).length === count;
for (const page of [anna, ben]) await page.waitForFunction(sgSystemParts, [sgSystem, 3]);
// On the face she clicked: across the wall's top edge in the plan and short of its middle, within
// its length.
for (const page of [anna, ben]) {
  const on = await box(page, sgSystem);
  const wall = await box(page, sgWall);
  const facts = { system: [on.x, on.y, on.width, on.height].map(Math.round), wall: [wall.x, wall.y, wall.width, wall.height].map(Math.round) };
  const onFace = on.y <= wall.y + 1 && on.y + on.height >= wall.y - 1 && on.y + on.height < wall.y + wall.height / 2;
  if (!onFace) console.log(`      the system and its wall, x y width height on the page: ${JSON.stringify(facts)}`);
  check(
    onFace && on.x >= wall.x - 1 && on.x + on.width <= wall.x + wall.width + 1,
    'it is drawn on the face Anna clicked, along its wall, with its three glazed panels',
  );
}
await shot(ben, 'ben-curtain-system');
await anna.click('#qat [data-act="stackundo"]');
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${sgSystem}"]`, { state: 'detached' });
await anna.click('#qat [data-act="stackredo"]');
for (const page of [anna, ben]) await page.waitForFunction(sgSystemParts, [sgSystem, 3]);
pass("Anna's undo takes the curtain system away in both browsers, and her redo brings it back");
// Each page's own build of the glazing, the wall and the system is the server's copy, read until it
// is (a checkpoint compares only what the server's own pass built, so one may never name them).
const sgBuilt = [sgId, sgWall, sgSystem];
const sgServerBodies = () =>
  anna.evaluate(
    ([base, ids]) => Promise.all(ids.map((id) => fetch(`${base}/shape/${id}?lod=0`).then((r) => (r.ok ? r.json() : null)).then((v) => v?.built?.result?.shape?.body ?? null))),
    [model, sgBuilt],
  );
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  let same = false;
  for (let tries = 0; tries < 300 && !same; tries += 1) {
    const here = await page.evaluate((ids) => ids.map((id) => window.spare.elements.get(id)?.shape?.body ?? null), sgBuilt);
    const there = await sgServerBodies();
    same = here.every((body, n) => body !== null && body === there[n]);
    if (!same) await page.waitForTimeout(200);
  }
  check(same, `${name}'s page builds the sloped glazing, its wall and the curtain system as the server does`);
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `and every body the server's checkpoints compared on ${name}'s page matched`);
}

// A click on a wall's face while the open model's curtain types are still being read, and another
// model opened before they come: the click was on the model left behind, so nothing is sent.
const sgOpenModel = async (id) => {
  await anna.locator(`[data-act="stackmodel"][data-model="${id}"]`).click();
  await anna.waitForFunction((want) => window.spare.model?.id === want && window.spare.pending.length === 0, id);
};
// Anna's page holds the Interiors model's curtain types, so on the Arch model it has none until read.
await sgOpenModel('interiors-model');
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:curtain"]');
await anna.waitForFunction(() => window.spare.curtainTypes?.key.split('/')[1] === 'interiors-model');
// Each read is held while `holding` is set, and goes on once let go. The hand is taken away only
// once every read's going on has finished: Playwright answers a read still in the hand itself when
// the hand is taken away, and the hand's own answer after that is refused ("already handled").
const sgCurtainReads = [];
const sgGoing = [];
let sgHolding = true;
const sgHoldCurtains = (route) => {
  const held = sgHolding ? new Promise((done) => sgCurtainReads.push(done)) : Promise.resolve();
  const going = held.then(() => route.continue());
  sgGoing.push(going);
  return going;
};
const sgLetGoCurtains = async () => {
  sgHolding = false;
  for (const done of sgCurtainReads.splice(0)) done();
  await Promise.allSettled(sgGoing);
};
const sgCurtainsRead = () => anna.evaluate(() => window.spare.asking.filter((a) => a.path.endsWith('/curtain-types')).length);
await anna.route('**/curtain-types', sgHoldCurtains);
try {
  await sgOpenModel('arch-model');
  await sgShowLevel(anna);
  // The tool stays picked when a model is opened, and its ribbon button puts a picked tool down.
  const sgFacing = () => document.querySelector('#hint')?.textContent.startsWith('Curtain system:');
  if (!(await anna.evaluate(sgFacing))) await anna.click('#ribbon [data-act="dtool"][data-a="architecture:curtain"]');
  await anna.waitForFunction(sgFacing);
  const sgSent = await anna.evaluate(() => window.spare.counter);
  const sgAsked = sgCurtainReads.length;
  const at = await box(anna, sgWall);
  await anna.mouse.click(at.x + at.width / 2, at.y + at.height / 4);
  await until(async () => sgCurtainReads.length, (n) => n > sgAsked, "Anna's click on the wall's face asks for the curtain types, and the read is held");
  await sgOpenModel('interiors-model');
  const sgReadAt = await sgCurtainsRead();
  const sgLetGo = sgCurtainReads.length;
  await sgLetGoCurtains();
  await anna.waitForFunction(([was, more]) => window.spare.asking.filter((a) => a.path.endsWith('/curtain-types')).length >= was + more, [sgReadAt, sgLetGo]);
  check(
    (await anna.evaluate(() => window.spare.counter)) === sgSent,
    'Anna opens the Interiors model before the types come: her click on the Arch model sends nothing to it',
  );
} finally {
  await sgLetGoCurtains();
  await anna.unroute('**/curtain-types', sgHoldCurtains);
}
await sgOpenModel('arch-model');

console.log('\n   Spot levels and coordinates');
// Covers: app/tools/annotate/spot.js server/src/spots.rs crates/construct-dimensions/
//   crates/construct-api/src/cloud/spots.rs app/tools/views/sectionview.js app/tools/project/views.js
//   crates/construct-views/ crates/construct-api/src/cloud/views.rs crates/construct-slabs/
//   crates/construct-api/src/cloud/floors.rs crates/construct-api/src/cloud/levels.rs
// Anna makes a level of her own (the spot deck, 30 m up, so its plan is clear ground whatever the
// sections before drew), its plan, and a floor on it; both pages open that plan. With the Spot
// Elevation tool she clicks the floor: the server lists the spot at her point, reading the floor's
// top from the project datum (+30000 mm, exactly), and the words beside the mark in both pages are
// the server's. She picks it and has it read from the spot deck instead (0 mm), moves it by its
// typed point, and a point off the floor is refused in the server's words. She deletes the floor:
// both pages say, in the server's words, that the spot has no host, and her undo brings the value
// back. With the Spot Coordinate tool she clicks the floor: north and east read from the model's
// origin until she sets the survey point in the tool's options, and then from it. With the floor
// deleted again the coordinate keeps its north and east, and both pages and her palette write the
// server's warning with them; her undo puts the floor back. She makes a
// section across the floor and both pages open it: with the spot elevation armed from the Annotate
// tab she places one by the floor and a place across the drawing, the server stands it on the
// floor's top behind that place, and both pages draw it (on a server with the geometry kernel, on
// the floor the server's drawing cuts). With the floor deleted under it, both pages still draw it at
// its place across with the server's warning, and a press picks it for Delete; her undos put it and
// the floor back, and one more takes it away in both. Delete removes the plan's spot elevation, and
// her undo puts it back. A first listing answered before an edit reaches the page is asked again
// (Ben's first ask is held while Anna lifts the floor). Ben only watches, so no claim of his is in
// her way.
const slLevel = { level: 'SL-L', name: 'Spot deck', elevation: '30000 mm' };
const slPlan = 'VP-sl';
const slSection = 'VS-sl';
const slLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const slListed = (view) => asAnna(`views/${view}/spots`);
// A stored length, `length:q0:<steps>`, in steps.
const slSteps = (text) => Number(String(text).split(':').pop());
// Waits until the spots the page holds satisfy a test, written as the source of a function of the
// listing (it is read in the page).
const slHeld = (page, source) =>
  page.waitForFunction((test) => {
    const held = window.spare.spots?.listing;
    // eslint-disable-next-line no-eval
    return Boolean(held) && eval(test)(held);
  }, source);
const slWords = (page, id) => page.locator(`#pv-canvas g.spot-mark[data-spot="${id}"] text[data-spot-words]`).allTextContents();
const slLeave = async (page) => {
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
};
// A point of the floor, in the model, where a press reaches the floor itself (a grid or a mark
// drawn over it would take the press): the first of a few, tried through the page's own drawing.
const slOnFloor = (page, floor) =>
  page.evaluate((id) => {
    const svg = document.querySelector('#pv-canvas svg');
    for (const y of [3500, 3000, 4000, 2500, 4500]) {
      for (const x of [4000, 3000, 5000, 2500, 5500]) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        if (document.elementFromPoint(at.x, at.y)?.closest('g.element')?.dataset.id === id) return [x, y];
      }
    }
    return null;
  }, floor);

// Each page back on the Architecture ribbon, whatever plan it shows.
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), slLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === slLevel.level), 'the spot deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Spot deck plan', level }),
  [slPlan, slLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === slPlan), "the spot deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot deck plan'));
  await page.waitForFunction((view) => window.spare.openView === view && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slPlan);
}
check((await slListed(slPlan)).spots.length === 0, 'the spot deck plan holds no spots to begin with');
await anna.evaluate((level) => {
  const at = (id, x, y) => ({ id, at: [`${x}`, `${y}`] });
  const corners = [at('a', 2000, 2000), at('b', 6000, 2000), at('c', 6000, 5000), at('d', 2000, 5000)];
  window.spare.edit('floor.create', { element: 'F-sl', type: 'floor-concrete-200', level, boundary: { outer: corners } });
}, slLevel.level);
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="F-sl"] .body');
await anna.waitForFunction(() => window.spare.pending.length === 0);
const slAt = await slOnFloor(anna, 'F-sl');
check(slAt !== null, `a press at ${JSON.stringify(slAt)} in Anna's plan reaches her floor`);

// The Spot Elevation tool: a click on the floor.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:spot-elevation"]').first().click();
await anna.waitForFunction(() => S.tool === 'spot-elevation');
await anna.waitForSelector('#pv-side select[data-key="spot-new-level"]');
await clickModel(anna, ...slAt);
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].text.length === 1');
const slFirst = (await slListed(slPlan)).spots[0];
check(
  slFirst.kind === 'elevation' && slFirst.host === 'F-sl' && slFirst.level === null && slSteps(slFirst.at.x) === slAt[0] * 6400 && slSteps(slFirst.at.y) === slAt[1] * 6400,
  "Anna's spot elevation stands on her floor at the point she clicked, read from the project datum, in the server's list",
);
check(
  slSteps(slFirst.height) === 30000 * 6400 && slFirst.text.join() === '+30000 mm' && slFirst.exact,
  `the server reads the floor's top there, exactly: ${slFirst.text}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`);
  check((await slWords(page, slFirst.id)).join() === slFirst.text.join(), `the words beside the mark in ${name}'s plan are the server's`);
}
await shot(anna, 'anna-spot-elevation');

// Picked, it reads from the spot deck; it moves by its typed point; a point off the floor is refused.
await slLeave(anna);
await clickModel(anna, ...slAt);
await anna.waitForFunction((id) => S.sel === id, slFirst.id);
await anna.waitForSelector(`#pv-side [data-spot="${slFirst.id}"]`);
await anna.locator(`#pv-side select[data-key="spot-level:${slFirst.id}"]`).selectOption(slLevel.level);
await slHeld(ben, `(l) => l.spots[0].level === "${slLevel.level}"`);
const slFromDeck = (await slListed(slPlan)).spots[0];
check(
  slFromDeck.text.join() === '0 mm' && slSteps(slFromDeck.height) === 30000 * 6400,
  `read from the spot deck, the server shows ${slFromDeck.text}: the same floor top, from another zero`,
);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`, slFromDeck.text.join()]);
}
pass('both plans write the new words beside the mark');
const slTo = [slAt[0] === 4000 ? 3000 : 4000, slAt[1]];
await anna.locator('#pv-side input[data-key="spot-at:x"]').fill(`${slTo[0]} mm`);
await anna.locator('#pv-side input[data-key="spot-at:x"]').press('Enter');
await slHeld(ben, `(l) => l.spots[0].at.x.endsWith(":${slTo[0] * 6400}")`);
check(slSteps((await slListed(slPlan)).spots[0].at.x) === slTo[0] * 6400, `Anna moves it by its typed point to x ${slTo[0]} mm, and Ben's page and the server have it there`);
await anna.locator('#pv-side input[data-key="spot-at:x"]').fill('9000 mm');
await anna.locator('#pv-side input[data-key="spot-at:x"]').press('Enter');
await anna.waitForSelector(`#pv-side [data-problem="spot:${slFirst.id}"]`);
check(
  (await anna.locator(`#pv-side [data-problem="spot:${slFirst.id}"]`).textContent()).includes('over no part of F-sl'),
  'a point off the floor is refused, in the server\'s words',
);
check(slSteps((await slListed(slPlan)).spots[0].at.x) === slTo[0] * 6400, 'and the spot stays where it was');
await anna.evaluate(() => select(null));

// A first listing worked out before an edit lands: Ben opens a second plan of the spot deck and comes
// back, and his page's first ask for the plan's spots is answered as the server has them then, but
// handed to his page only after Anna's move of the floor 300 mm up has reached it. An entry that comes
// before the first listing has the page ask again, so it shows the spot on the moved floor
// (+300 mm from the spot deck), not the answer from before. Her undo lowers the floor again.
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Spot deck plan two', level }),
  ['VP-sl2', slLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === 'VP-sl2'), 'a second plan of the spot deck is made');
await ben.click(slLeaf('Spot deck plan two'));
await ben.waitForFunction((view) => window.spare.openView === view && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), 'VP-sl2');
let slLetGo = () => {};
const slGate = new Promise((resolve) => {
  slLetGo = resolve;
});
let slAnswered = () => {};
const slFirstAnswer = new Promise((resolve) => {
  slAnswered = resolve;
});
let slAsked = false;
const slHoldFirst = async (route) => {
  if (slAsked) {
    await route.continue();
    return;
  }
  slAsked = true;
  const response = await route.fetch();
  slAnswered();
  await slGate;
  await route.fulfill({ response });
};
await ben.route(`**/views/${slPlan}/spots`, slHoldFirst);
try {
  await ben.click(slLeaf('Spot deck plan'));
  await slFirstAnswer;
  check(await ben.evaluate((view) => window.spare.openView === view && window.spare.spots.listing === null, slPlan), "Ben's page waits for its first listing of the plan, which the server has answered");
  const slLow = await anna.evaluate(() => window.spare.elements.get('F-sl').el.placement);
  await anna.evaluate((p) => window.spare.edit('element.move', { element: 'F-sl', placement: { x: p.x, y: p.y, z: p.z + 300 } }), slLow);
  await ben.waitForFunction((z) => window.spare.elements.get('F-sl')?.el.placement.z === z, slLow.z + 300);
  slLetGo();
  await slHeld(ben, '(l) => l.spots[0].text.join() === "+300 mm"');
  check((await slListed(slPlan)).spots[0].text.join() === '+300 mm', 'the server reads the spot on the floor moved 300 mm up: +300 mm');
  await ben.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`, '+300 mm']);
  pass("Ben's page asks again for an entry that came before its first listing, and writes the moved floor's +300 mm");
} finally {
  slLetGo();
  await ben.unroute(`**/views/${slPlan}/spots`, slHoldFirst);
}
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots[0].text.join() === "0 mm"');
pass("Anna's undo lowers the floor, and Ben's page shows 0 mm again");

// The floor deleted: no number, the server's words; Anna's undo brings the value back.
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots[0].text.length === 0');
const slGone = (await slListed(slPlan)).spots[0];
check(slGone.warnings[0]?.kind === 'spot.host_missing' && slGone.warnings[0].elements.join() === `${slFirst.id},F-sl`, 'with its floor deleted, the server lists the spot with a warning naming it and the floor, and no value');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="warning"]`);
  check((await slWords(page, slFirst.id)).join() === `! ${slGone.warnings[0].words}`, `${name}'s plan writes the server's warning beside the mark, not a number`);
}
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots[0].text.join() === "0 mm"');
pass("Anna's undo puts the floor back, and both pages show the spot's value again");

// The Spot Coordinate tool: north and east from the model's origin, then from the survey point.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:spot-coordinate"]').first().click();
await anna.waitForFunction(() => S.tool === 'spot-coordinate');
await anna.waitForSelector('#pv-side [data-spot-survey-unset]');
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="F-sl"] .body');
const slAt2 = await slOnFloor(anna, 'F-sl');
check(slAt2 !== null, `a press at ${JSON.stringify(slAt2)} reaches the floor, which the undo put back`);
await clickModel(anna, ...slAt2);
await slHeld(ben, '(l) => l.spots.some((s) => s.kind === "coordinate" && s.text.length === 2)');
const slCoordinate = (await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate');
check(
  slCoordinate.text.join() === `N ${slAt2[1]} mm,E ${slAt2[0]} mm` && !(await slListed(slPlan)).survey.set,
  `with no survey point set, the spot coordinate reads from the model's origin: ${slCoordinate.text}`,
);
await slHeld(anna, '(l) => l.spots.some((s) => s.kind === "coordinate" && s.text.length === 2)');
await anna.locator('#pv-side input[data-spot-survey="north"]').fill('1000000 mm');
await anna.locator('#pv-side input[data-spot-survey="east"]').fill('500000 mm');
await anna.click('#pv-side [data-act="stackspotsurvey"]');
await slHeld(ben, '(l) => l.survey.set');
const slSurveyed = `N ${1000000 + slAt2[1]} mm,E ${500000 + slAt2[0]} mm`;
await slHeld(ben, `(l) => l.spots.find((s) => s.kind === "coordinate").text.join() === "${slSurveyed}"`);
check((await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate').text.join() === slSurveyed, `the survey point set, the server reads it from there: ${slSurveyed}`);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slCoordinate.id}"] text[data-spot-words="value"]`, slSurveyed]);
  pass(`${name}'s plan writes the new north and east beside the mark`);
}
await shot(ben, 'ben-spot-coordinate');
await slLeave(anna);

// The floor deleted again, now that a spot coordinate stands on it too: the coordinate keeps its
// north and east, which its point in plan still gives, and both pages write the server's warning
// under them beside its mark, as Anna's palette does when she picks it. Her undo puts the floor back.
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots.every((s) => s.warnings.length === 1)');
const slOrphan = (await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate');
check(
  slOrphan.text.join() === slSurveyed && slOrphan.warnings[0].kind === 'spot.host_missing',
  `with its floor deleted, the server keeps the coordinate's north and east and gives the warning: ${slOrphan.warnings[0].words}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slOrphan.id}"] text[data-spot-words="warning"]`);
  check((await slWords(page, slOrphan.id)).join() === `${slSurveyed},! ${slOrphan.warnings[0].words}`, `${name}'s plan writes the coordinate's north and east and, under them, the server's warning`);
}
await anna.evaluate((id) => select(id), slOrphan.id);
await anna.waitForSelector(`#pv-side [data-spot="${slOrphan.id}"] [data-spot-warnings] [data-warning="spot.host_missing"]`);
const slPicked = anna.locator(`#pv-side [data-spot="${slOrphan.id}"]`);
check(
  (await slPicked.locator('[data-spot-text]').allTextContents()).join() === slSurveyed && (await slPicked.locator('[data-spot-warnings] li').allTextContents()).join() === slOrphan.warnings[0].words,
  "Anna's palette for the picked coordinate shows its north and east and the server's warning",
);
await anna.evaluate(() => select(null));
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.every((s) => s.warnings.length === 0)');
pass("Anna's undo puts the floor back, and both pages show the spots' values with no warning");

// A section across the floor, along the plan's x: both pages open it. Looking left of its line it
// looks along +y, so its drawing's x is the model's x.
await anna.evaluate(
  (view) => window.spare.edit('view.create', { view, kind: 'section', name: 'Spot section', from: { x: '1500 mm', y: '3500 mm' }, to: { x: '6500 mm', y: '3500 mm' }, look: 'left', depth: '1000 mm' }),
  slSection,
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === slSection), 'the section across the floor is made');
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot section'));
  await page.waitForFunction((view) => S.view === `sec-${view}` && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slSection);
}
const slEmpty = await slListed(slSection);
check(slEmpty.view_kind === 'section' && slEmpty.refusal === null && slEmpty.spots.length === 0, 'the section can hold spots, and holds none yet');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.click('#ribbon [data-act="stackspotarm"][data-a="elevation"]');
await anna.waitForSelector('#pv-side [data-spot-across-form]');
check((await anna.evaluate((view) => S.view === `sec-${view}`, slSection)), 'arming a spot leaves the section open');
await anna.locator('#pv-side select[data-key="spot-new-host"]').selectOption('F-sl');
await anna.locator('#pv-side input[data-key="spot-new-across"]').fill('4500 mm');
await anna.click('#pv-side [data-act="stackspotplace"]');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place');
const slCut = (await slListed(slSection)).spots[0];
check(
  slSteps(slCut.at.x) === 4500 * 6400 && slSteps(slCut.at.y) === 3500 * 6400 && slSteps(slCut.place.x) === 4500 * 6400 && slSteps(slCut.place.y) === 30000 * 6400 && slCut.text.join() === '+30000 mm',
  "the server stands Anna's spot on the floor's top where the section's line crosses it, 4500 mm across its drawing and 30 m up",
);
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"]`, { state: 'attached' });
pass('both pages draw it in the section');
// Both pages draw its mark with its tip where the server stands the spot: 4500 mm across and 30 m
// up the sheet (the drawing's y is written negated), read from the mark's own numbers. A floor is
// not in a section's drawing yet (server/src/section.rs names floors among what it does not draw),
// so the mark is held to the server's place rather than to a cut.
const slTipAt = (markAt) => document.querySelector(markAt)?.getAttribute('d')?.match(/^M(-?[\d.]+) (-?[\d.]+)/)?.slice(1).map(Number) ?? null;
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const tip = await (await page.waitForFunction(slTipAt, `#pv-canvas g.spot-mark[data-spot="${slCut.id}"] path`)).jsonValue();
  check(tip[0] === 4500 && tip[1] === -30000, `${name}'s page draws the mark with its tip where the server stands the spot, 4500 mm across and 30 m up (${JSON.stringify(tip)})`);
}
await shot(anna, 'anna-spot-in-section');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !window.spare.spots.armed);

// The floor deleted under the section's spot: it has no height there, so no place up the drawing, but
// the server still gives its place across (4500 mm), and both pages draw its mark there on the
// project's zero, with the server's warning beside it. A press on the mark picks it, its palette writes
// the warning and its place across, and Delete removes it. Two undos put the spot and then the floor
// back, and it stands on the floor again.
const slTipIs = ([markAt, x, y]) => {
  const tip = document.querySelector(markAt)?.getAttribute('d')?.match(/^M(-?[\d.]+) (-?[\d.]+)/)?.slice(1).map(Number);
  return Boolean(tip) && tip[0] === x && tip[1] === y;
};
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place === null && l.spots[0].warnings.length === 1');
const slAdrift = (await slListed(slSection)).spots[0];
check(
  slAdrift.id === slCut.id && slAdrift.place === null && slSteps(slAdrift.across) === 4500 * 6400 && slAdrift.text.length === 0 && slAdrift.warnings[0].kind === 'spot.host_missing',
  `with its floor deleted, the server lists the section's spot with no place up the drawing, its place across (4500 mm) and the warning: ${slAdrift.warnings[0].words}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(slTipIs, [`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] path`, 4500, 0]);
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] text[data-spot-words="warning"]`, { state: 'attached' });
  check((await slWords(page, slCut.id)).join() === `! ${slAdrift.warnings[0].words}`, `${name}'s page draws the spot 4500 mm across on the project's zero, with the server's warning`);
}
await anna.locator(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] circle[fill="transparent"]`).dispatchEvent('pointerdown', { button: 0 });
await anna.waitForFunction((id) => S.sel === id, slCut.id);
await anna.waitForSelector(`#pv-side [data-spot="${slCut.id}"] [data-spot-warnings] [data-warning="spot.host_missing"]`);
check(
  (await anna.locator(`#pv-side input[data-key="spot-across:${slCut.id}"]`).inputValue()).includes('4500'),
  "a press on the mark picks it: Anna's palette writes the warning and its place across, 4500 mm",
);
// The key goes to the page, not to a palette input the place across was typed in.
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Delete');
await slHeld(ben, '(l) => l.spots.length === 0');
check((await slListed(slSection)).spots.length === 0, 'Delete removes the spot with no floor under it, in the server and both pages');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].warnings.length === 1');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place !== null && l.spots[0].text.join() === "+30000 mm"');
pass("Anna's two undos put the spot back and then its floor: it stands on the floor again, in both pages");

await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 0');
check((await slListed(slSection)).spots.length === 0, "Anna's undo takes the section's spot away, in both pages and the server");

// Back in the plan: Delete removes the picked spot elevation; her undo puts it back.
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot deck plan'));
  await page.waitForFunction((view) => window.spare.openView === view && !S.view.startsWith('sec-') && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slPlan);
}
const slNow = (await slListed(slPlan)).spots.find((s) => s.id === slFirst.id);
await clickModel(anna, slSteps(slNow.at.x) / 6400, slSteps(slNow.at.y) / 6400);
await anna.waitForFunction((id) => S.sel === id, slFirst.id);
await anna.keyboard.press('Delete');
await slHeld(ben, `(l) => !l.spots.some((s) => s.id === "${slFirst.id}")`);
check(!(await slListed(slPlan)).spots.some((s) => s.id === slFirst.id), 'Delete removes the spot elevation: the server and both pages have it no more');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, `(l) => l.spots.some((s) => s.id === "${slFirst.id}" && s.text.join() === "0 mm")`);
pass("Anna's undo puts the same spot back, reading as before");
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the spots, matches the server's`);
}
console.log('\n   Auto dimensions');
// Covers: app/tools/annotate/auto-dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/architecture/dimension.js crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/hosting.rs
// Anna makes a level of her own (the auto deck, 40 m up, so its plan is clear ground whatever the
// sections before drew), its plan, a wall 6 m long on it and a 900 mm door whose centre is 3 m
// along it; both pages open that plan. She takes Auto Dimension from the Annotate tab's Dimension
// panel, picks the wall and clicks an empty place: the server makes one string along the wall,
// from its start through the door's centre to its end (3000 mm and 3000 mm, exactly), and both
// pages draw it with the server's values. With the door's edges asked for in the tool's options,
// the next string runs from the wall's start to each edge of the door and on to the wall's end.
// Her two undos take the strings away in both pages. With a second wall beside the first and two
// grid lines across both: a press on the door picks its wall; one wall by its reference line is
// refused, the server's words shown beside the tool and the pick kept; the two walls side by side,
// the openings with the grid lines ticked, and the grid lines alone each make their string. Last,
// with a column and a grid line at an angle across the first wall: a press on the column picks
// nothing and says why, and nothing is sent; a double click on an empty place makes one string and
// one entry of the log; and the note on what that string left out (the grid line at an angle) is
// shown in the tool's palette until the picks change or the tool is put down.
const adLevel = { level: 'AD-L', name: 'Auto deck', elevation: '40000 mm' };
const adPlan = 'VP-ad';
const adListed = async () => (await asAnna(`views/${adPlan}/dimensions`)).dimensions;
const adTexts = (page, id) => page.locator(`#pv-canvas g.dim[data-dim="${id}"] text.dimt[data-segment]`).allTextContents();
// Waits until the dimensions the page holds satisfy a test, written as the source of a function of
// the list (it is read in the page).
const adHeld = (page, source) =>
  page.waitForFunction((test) => {
    const held = window.spare.dimensions?.list;
    // eslint-disable-next-line no-eval
    return Array.isArray(held) && eval(test)(held);
  }, source);
// The first of `points` (model millimetres) where a press in the page's plan reaches what `wanted`
// says: an element by its ID, or (null) nothing drawn at all.
const adWhere = (page, wanted, points) =>
  page.evaluate(
    ([id, tries]) => {
      const svg = document.querySelector('#pv-canvas svg');
      for (const [x, y] of tries) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        const hit = document.elementFromPoint(at.x, at.y);
        if (!hit || !svg.contains(hit)) continue;
        const element = hit.closest('g.element')?.dataset.id ?? null;
        const drawn = hit.closest('g.element, g.datum, g.dim, g.spot-mark, g.auto-dim-pick');
        if (id ? element === id : !drawn) return [x, y];
      }
      return null;
    },
    [wanted, points],
  );

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), adLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === adLevel.level), 'the auto deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Auto deck plan', level }),
  [adPlan, adLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === adPlan), "the auto deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Auto deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view && Array.isArray(window.spare.dimensions?.list), adPlan);
}
check((await adListed()).length === 0, 'the auto deck plan holds no dimensions to begin with');
await anna.evaluate((level) => {
  window.spare.edit('wall.draw', { element: 'W-ad', type: 'wall-concrete-200', level, start: ['2000', '4000'], end: ['8000', '4000'], height: '2700 mm' });
}, adLevel.level);
await anna.waitForFunction(() => window.spare.elements.get('W-ad')?.shape?.names?.some((name) => name.role === 'exterior'));
// The door as the door tool places one: on the wall's exterior face, by the name the geometry gave
// it, its near edge 2550 mm along the wall from its start, so its centre is 3000 mm along.
await anna.evaluate(() => {
  const face = window.spare.elements.get('W-ad').shape.names.find((name) => name.role === 'exterior').name;
  const recipe = { owner: 'construct', schema: 1, op: 'door.single', op_version: 1, args: { width: 900, thickness: 200, height: 2100 } };
  window.spare.edit('hosted.place', { element: 'D-ad', kind: 'door', host: 'W-ad', face, along: '2550 mm', up: '0 mm', recipe });
});
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="D-ad"]', { state: 'attached' });
await anna.waitForFunction(() => window.spare.pending.length === 0);
const adOnWall = await adWhere(anna, 'W-ad', [[3000, 4000], [7000, 4000], [3500, 4000], [6500, 4000], [2500, 4000], [7500, 4000]]);
const adEmpty = [];
for (const y of [2500, 1500, 6000, 7000, 1000, 8000]) {
  const found = await adWhere(anna, null, [[5000, y], [4000, y], [6000, y], [3000, y], [7000, y]]);
  if (found) adEmpty.push(found);
}
check(adOnWall !== null && adEmpty.length >= 2, `a press at ${JSON.stringify(adOnWall)} reaches Anna's wall, and ${JSON.stringify(adEmpty.slice(0, 2))} reach nothing drawn`);

// The tool, from the Annotate tab's Dimension panel: the wall picked, then an empty place.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:auto-dim"]').first().click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
check(
  (await anna.locator('#pv-side select[data-key="auto-dim-what"]').inputValue()) === 'openings' &&
    (await anna.locator('#pv-side select[data-key="auto-dim-openings"]').inputValue()) === 'centres',
  "the tool's options begin with a wall's openings, by their centres",
);
await clickModel(anna, ...adOnWall);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check((await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad', "Anna picks her wall, and the tool's palette lists it");
await clickModel(anna, ...adEmpty[0]);
await adHeld(ben, '(l) => l.length === 1 && l[0].segments.length === 2');
const [adFirst] = await adListed();
check(
  adFirst.layout.kind === 'horizontal' &&
    adFirst.references.map((r) => `${r.feature} ${r.element}`).join(', ') === 'wall.end.start W-ad, centre D-ad, wall.end.end W-ad' &&
    adFirst.segments.map((s) => s.text).join(', ') === '3000 mm, 3000 mm',
  `the server makes one string along the wall: its start, the door's centre and its end, 3000 mm and 3000 mm (${adFirst.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 2, `#pv-canvas g.dim[data-dim="${adFirst.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adFirst.id)).join() === adFirst.segments.map((s) => s.text).join(), `${name}'s plan draws the string with the server's values`);
}
check((await anna.locator('#pv-canvas g.auto-dim-pick').count()) === 0, 'the picks go once the string is asked for');
await shot(anna, 'anna-auto-dimension');

// The door's edges, asked for in the tool's options.
await anna.locator('#pv-side select[data-key="auto-dim-openings"]').selectOption('edges');
await anna.waitForFunction(() => window.spare.autoDimensions.openings === 'edges');
await clickModel(anna, ...adOnWall);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"]');
await clickModel(anna, ...adEmpty[1]);
await adHeld(ben, '(l) => l.length === 2');
const adEdges = (await adListed()).find((d) => d.id !== adFirst.id);
check(
  adEdges.references.map((r) => `${r.feature} ${r.element}`).join(', ') === 'wall.end.start W-ad, edge.start D-ad, edge.end D-ad, wall.end.end W-ad' &&
    adEdges.segments.map((s) => s.text).join(', ') === '2550 mm, 900 mm, 2550 mm',
  `with the edges asked for, the string runs from the wall's start to each edge of the door and on to its end (${adEdges.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${adEdges.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adEdges.id)).join() === adEdges.segments.map((s) => s.text).join(), `${name}'s plan draws the second string with the server's values`);
}

// Each string is one step: two undos take them away, in both pages and the server.
await anna.keyboard.press('Escape');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await adHeld(ben, `(l) => l.length === 1 && l[0].id === "${adFirst.id}"`);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await adHeld(ben, '(l) => l.length === 0');
await adHeld(anna, '(l) => l.length === 0');
check((await adListed()).length === 0, "Anna's two undos take both strings away, in the server and both pages");
for (const page of [anna, ben]) await page.waitForFunction(() => !document.querySelector('#pv-canvas g.dim[data-kind="dimension"]'));
pass('neither page draws a string any more');

// A second wall 3 m beside the first, and two grid lines across both, at x 3170 and 6230, where no
// grid of the sections before lies.
await anna.evaluate((level) => {
  window.spare.edit('wall.draw', { element: 'W-ad2', type: 'wall-concrete-200', level, start: ['2000', '7000'], end: ['8000', '7000'], height: '2700 mm' });
  window.spare.edit('grid.create', { grid: 'G-ad1', name: 'AD1', x0: '3170', y0: '1000', x1: '3170', y1: '9000' });
  window.spare.edit('grid.create', { grid: 'G-ad2', name: 'AD2', x0: '6230', y0: '1000', x1: '6230', y1: '9000' });
}, adLevel.level);
for (const page of [anna, ben]) {
  await page.waitForSelector('#pv-canvas g.element[data-id="W-ad2"]', { state: 'attached' });
  await page.waitForSelector('#pv-canvas g.datum.own[data-datum="G-ad2"]', { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
// The first of `points` where a press in Anna's plan reaches the grid line `id`.
const adOnGrid = (id, points) =>
  anna.evaluate(
    ([grid, tries]) => {
      const svg = document.querySelector('#pv-canvas svg');
      for (const [x, y] of tries) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        const hit = document.elementFromPoint(at.x, at.y);
        if (hit && svg.contains(hit) && hit.closest('g.datum.own')?.dataset.datum === grid) return [x, y];
      }
      return null;
    },
    [id, points],
  );
// An empty place in Anna's plan as it is now: the strings made below are drawn where they go.
const adFree = () => adWhere(anna, null, [[4000, 5500], [5800, 5500], [4000, 2500], [5800, 2500], [4000, 8500], [5800, 8500], [7000, 5500], [2600, 5500]]);
const adOnWallNow = await adWhere(anna, 'W-ad', [[3600, 4000], [4000, 4000], [7000, 4000], [2500, 4000], [6800, 4000], [7500, 4000]]);
const adOnDoor = await adWhere(anna, 'D-ad', [[5000, 4000], [4800, 4000], [5200, 4000], [5000, 3950], [5000, 4050], [4700, 4000], [5300, 4000]]);
const adOnSecond = await adWhere(anna, 'W-ad2', [[4000, 7000], [5000, 7000], [7000, 7000], [2500, 7000], [7500, 7000], [3600, 7000]]);
check(
  adOnWallNow !== null && adOnDoor !== null && adOnSecond !== null && (await adFree()) !== null,
  `presses at ${JSON.stringify([adOnWallNow, adOnDoor, adOnSecond])} reach the first wall, the door and the second wall, and ${JSON.stringify(await adFree())} nothing drawn`,
);

// The tool again. A press on the door picks the wall it is in, as the tool picks walls.
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:auto-dim"]').first().click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
await clickModel(anna, ...adOnDoor);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check(
  (await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad' &&
    (await anna.locator('#pv-side [data-problem="auto-dim"]').count()) === 0,
  'a press on the door picks the wall it is in, and nothing is refused',
);

// Walls side by side, by their reference lines, with the one wall picked: there is one place to
// measure to. The server refuses the string, the tool's palette says why in the server's words,
// and the pick stays, to add to and try again.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('walls');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-measure"]');
await anna.locator('#pv-side select[data-key="auto-dim-measure"]').selectOption('lines');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'walls' && window.spare.autoDimensions.measure === 'lines');
await clickModel(anna, ...(await adFree()));
await anna.waitForSelector('#pv-side [data-problem="auto-dim"]');
const adRefusal = await anna.locator('#pv-side [data-problem="auto-dim"]').textContent();
check(
  adRefusal === 'There is only one place there to measure to, and a dimension measures between two at least.',
  `the refusal shows beside the tool in the server's words (${adRefusal})`,
);
check(
  (await anna.locator('#pv-canvas g.auto-dim-pick[data-element="W-ad"]').count()) === 1 &&
    (await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad' &&
    (await adListed()).length === 0,
  'the pick stays after the refusal, and the server holds no string',
);

// By their faces, with the second wall picked too: the string runs across both, each wall's
// thickness (its type's, as the server lists it: a section before lines the concrete) and the 3 m
// between their lines less one thickness; the picks go once the server takes it.
const adThickness = (await asAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200').thickness;
const adFaces = [adThickness, `${3000 - parseFloat(adThickness)} mm`, adThickness].join(', ');
await anna.locator('#pv-side select[data-key="auto-dim-measure"]').selectOption('faces');
await anna.waitForFunction(() => window.spare.autoDimensions.measure === 'faces');
await clickModel(anna, ...adOnSecond);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="1"][data-element="W-ad2"]');
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 1');
const [adAcross] = await adListed();
check(
  adAcross.layout.kind === 'vertical' &&
    adAcross.references.map((r) => r.element).join() === 'W-ad,W-ad,W-ad2,W-ad2' &&
    adAcross.references.every((r) => r.feature.startsWith('wall.face.')) &&
    adAcross.segments.map((s) => s.text).join(', ') === adFaces,
  `walls side by side: the string runs across both walls' faces, ${adFaces} (${adAcross.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${adAcross.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adAcross.id)).join() === adAcross.segments.map((s) => s.text).join(), `${name}'s plan draws the string across the walls with the server's values`);
}
await anna.waitForFunction(() => !document.querySelector('#pv-canvas g.auto-dim-pick'));
pass('the picks go once the server takes the string');

// A wall's openings with the grid lines across it, ticked in the tool's options: the string takes
// both grid lines as well as the wall's ends and the door's centre.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('openings');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-openings"]');
await anna.locator('#pv-side select[data-key="auto-dim-openings"]').selectOption('centres');
await anna.locator('#pv-side input[data-key="auto-dim-grids"]').check();
await anna.waitForFunction(() => {
  const ad = window.spare.autoDimensions;
  return ad.what === 'openings' && ad.openings === 'centres' && ad.grids === true;
});
await clickModel(anna, ...adOnWallNow);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 2');
const adWithGrids = (await adListed()).find((d) => d.id !== adAcross.id);
const adWithGridsRefs = adWithGrids.references.map((r) => `${r.feature} ${r.element}`);
check(
  ['wall.end.start W-ad', 'grid.line G-ad1', 'centre D-ad', 'grid.line G-ad2', 'wall.end.end W-ad'].every((r) => adWithGridsRefs.includes(r)),
  `with the grids box ticked, the string takes the grid lines across the wall (${adWithGridsRefs.join(', ')})`,
);

// Grid lines: Anna picks AD1, and the string runs across it and every straight grid line that runs
// with it, AD2 among them; both pages draw it with the server's values.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('grid');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'grid' && window.spare.autoDimensions.picks.length === 0);
const adOnFirstGrid = await adOnGrid('G-ad1', [[3170, 5000], [3170, 6000], [3170, 3000], [3170, 8000], [3170, 2000], [3170, 8800], [3170, 1200], [3170, 4500]]);
check(adOnFirstGrid !== null, `a press at ${JSON.stringify(adOnFirstGrid)} reaches grid AD1`);
await clickModel(anna, ...adOnFirstGrid);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="G-ad1"]');
check((await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'AD1', "Anna picks grid AD1, and the tool's palette lists it by its name");
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 3');
const adAlongGrids = (await adListed()).find((d) => d.id !== adAcross.id && d.id !== adWithGrids.id);
const adAlongGridsRefs = adAlongGrids.references.map((r) => `${r.feature} ${r.element}`);
check(
  adAlongGrids.references.every((r) => r.feature === 'grid.line') && adAlongGridsRefs.includes('grid.line G-ad1') && adAlongGridsRefs.includes('grid.line G-ad2'),
  `the string of grid lines runs across AD1 and AD2 (${adAlongGridsRefs.join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(
    ([at, count]) => document.querySelectorAll(at).length === count,
    [`#pv-canvas g.dim[data-dim="${adAlongGrids.id}"] text.dimt[data-segment]`, adAlongGrids.segments.length],
  );
  check((await adTexts(page, adAlongGrids.id)).join() === adAlongGrids.segments.map((s) => s.text).join(), `${name}'s plan draws the string of grid lines with the server's values`);
}

// The tool's own presses. A column, and a grid line AD3 at an angle across the first wall at x 7000,
// where no string drawn above lies.
if (!(await asAnna('columns')).types.some((t) => t.id === 'column-concrete-400x400')) {
  await anna.evaluate(() => window.spare.edit('column.defaults', {}));
  await until(() => asAnna('columns'), (view) => view.types.some((t) => t.id === 'column-concrete-400x400'), 'the default column types are made');
}
await anna.evaluate((level) => {
  window.spare.edit('column.place', { element: 'AD-col', type: 'column-concrete-400x400', level, at: ['7600', '1500'], height: '2700 mm' });
  window.spare.edit('grid.create', { grid: 'G-ad3', name: 'AD3', x0: '6600', y0: '3000', x1: '7400', y1: '5000' });
}, adLevel.level);
for (const page of [anna, ben]) {
  await page.waitForFunction(() => window.spare.elements.get('AD-col')?.shape);
  await page.waitForSelector('#pv-canvas g.datum.own[data-datum="G-ad3"]', { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
const adOnColumn = await adWhere(anna, 'AD-col', [[7600, 1500], [7500, 1400], [7700, 1600], [7500, 1600], [7700, 1400]]);
const adOnWallLast = () => adWhere(anna, 'W-ad', [[3600, 4000], [4000, 4000], [2500, 4000], [4400, 4000], [5800, 4000], [6600, 4000]]);
// An empty place in Anna's plan as it is now, among more than adFree tries: the strings above take
// some of those.
const adRoom = () =>
  adWhere(anna, null, [[5000, 6300], [3600, 6300], [7000, 6300], [5000, 3200], [4000, 1200], [5000, 1200], [2600, 3200], [5000, 9500], [4000, 8500], [5800, 8500], [4000, 5500], [5800, 5500]]);
check(
  adOnColumn !== null && (await adOnWallLast()) !== null && (await adRoom()) !== null,
  `presses at ${JSON.stringify([adOnColumn, await adOnWallLast()])} reach Anna's column and her first wall, and ${JSON.stringify(await adRoom())} nothing drawn`,
);
// Anna's page's socket is listened to from here: each dimension.auto it sends, and each entry of one
// of hers that comes back.
await anna.evaluate(() => {
  const heard = { sent: 0, entries: 0 };
  const listened = new WeakSet();
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'dimension.auto') heard.sent += 1;
    if (!listened.has(this)) {
      listened.add(this);
      this.addEventListener('message', (event) => {
        const got = JSON.parse(event.data);
        if (got.t === 'entry' && got.entry.cmd === 'dimension.auto' && got.entry.client === window.spare.client) heard.entries += 1;
      });
    }
    return send.call(this, data);
  };
  window.adHeard = heard;
});
const adHeardNow = () => anna.evaluate(() => ({ ...window.adHeard, pending: window.spare.pending.length, picks: window.spare.autoDimensions.picks.map((pick) => pick.id), says: document.querySelector('#toast-m')?.textContent ?? '' }));

// A press on something that is not a wall picks nothing, says why in words, and sends nothing.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('openings');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'openings' && window.spare.autoDimensions.picks.length === 0);
const adNotAWall = `${await anna.evaluate(() => window.spare.elements.get('AD-col').el.name || 'AD-col')} is not a wall, nor a door, window or opening in one: pick walls.`;
await clickModel(anna, ...adOnColumn);
const adColumnPressed = await adHeardNow();
check(adColumnPressed.picks.length === 0 && adColumnPressed.says === adNotAWall, `a press on the column picks nothing, and says why (${JSON.stringify(adColumnPressed)})`);
await clickModel(anna, ...(await adRoom()));
const adNothingPicked = await adHeardNow();
check(
  adNothingPicked.sent === 0 && adNothingPicked.pending === 0 && adNothingPicked.says === 'Pick a wall first.' && (await adListed()).length === 3,
  `so a press on an empty place then sends nothing and asks for a wall first (${JSON.stringify(adNothingPicked)})`,
);
await clickModel(anna, ...(await adOnWallLast()));
await clickModel(anna, ...adOnColumn);
const adWallKept = await adHeardNow();
check(adWallKept.picks.join() === 'W-ad' && adWallKept.says === adNotAWall && adWallKept.sent === 0, `with her wall picked, a press on the column leaves the pick as it was (${JSON.stringify(adWallKept)})`);

// A double click on an empty place is one action: one string, one entry of the log, never two.
// The grid line at an angle is left out of it, and the tool's palette shows the server's note.
const [adDoubleX, adDoubleY] = await onScreen(anna, ...(await adRoom()));
await anna.mouse.dblclick(adDoubleX, adDoubleY);
await anna.waitForFunction(() => window.adHeard.entries >= 1 && window.spare.pending.length === 0);
await adHeld(ben, '(l) => l.length >= 4');
const adDoubled = await adHeardNow();
const adWithNote = (await adListed()).filter((d) => ![adAcross.id, adWithGrids.id, adAlongGrids.id].includes(d.id));
check(
  adDoubled.sent === 1 && adDoubled.entries === 1 && adWithNote.length === 1,
  `a double click on an empty place sends one string and the log takes one entry (${JSON.stringify(adDoubled)}; ${adWithNote.length} new strings)`,
);
const adNote = adWithNote[0].note;
await anna.waitForSelector('#pv-side [data-auto-dim-note]');
check(
  typeof adNote === 'string' && adNote.includes('grid G-ad3 crosses W-ad at an angle') && (await anna.locator('#pv-side [data-auto-dim-note]').textContent()) === adNote,
  `the grid line at an angle is left out, and the tool's palette shows the server's note on it (${adNote})`,
);

// The note is on the string just made: it goes when the picks change, and when the tool is put down.
await clickModel(anna, ...(await adOnWallLast()));
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check((await anna.locator('#pv-side [data-auto-dim-note]').count()) === 0, 'once she picks a wall again, the note on the last string goes from the palette');
await clickModel(anna, ...(await adRoom()));
await adHeld(ben, '(l) => l.length === 5');
await anna.waitForSelector('#pv-side [data-auto-dim-note]');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-act="dtool"][data-a="architecture:auto-dim"]').first().click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
check((await anna.locator('#pv-side [data-auto-dim-note]').count()) === 0, 'put down and taken up again, the tool shows no note of a string made before');
await anna.evaluate(() => ACT.seltool());
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the auto dimensions, matches the server's`);
}

console.log('\n   Profiles, made and changed in a dialog');
// Covers: app/tools/project/profiles.js app/tools/project/profile-outline.js server/src/profiles.rs
//   crates/construct-profiles/ crates/construct-api/src/cloud/profiles.rs crates/construct-curtain/
//   crates/construct-api/src/cloud/curtains.rs crates/construct-regen/src/curtain_corners.rs
// The model's profiles, in a dialog. The server lists the kinds of profile, each with its sizes,
// and Anna's Manage, Profiles dialog offers a new profile of each kind the server lists, with a
// field for each size the server names that is a length. A tee whose flange is as deep as the tee is refused
// in the server's words under the form and nothing is made; with its depth put right the tee is
// made, the server lists it, and both dialogs show it with a drawing of the outline the server
// gave, what it is and its sizes. Anna makes a curtain wall type whose mullions are made from the
// tee and draws a curtain wall of it on a level of her own (the profile deck, 90 m up, so its plan
// is clear ground whatever the sections before drew): both pages build its two tees and three
// panels as the server does, and both dialogs say the type's mullions are made from the tee. She
// changes the tee's depth in the dialog: the server lists the new depth, Ben's dialog shows it and
// that Anna is working on the tee, its fields closed to him, and both pages build the wall again
// as the server now does. She lets go; Ben renames the tee, and his undo takes the name back, in
// both dialogs. Anna copies the tee and changes the copy to a rectangle, its width and depth
// carried over. Taking the tee out asks for a profile in its place: with the copy there, the
// server takes the tee out and makes the type's mullions from the copy, and both pages build the
// wall again; her undo puts the tee and the type back. Each kind is shown by its own name.
const pfHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await pfHome(anna);
await pfHome(ben);
const pfLevel = { level: 'PF-L', name: 'Profile deck', elevation: '90000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), pfLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === pfLevel.level), 'the profile deck level is made');
const pfCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
// A page shows the profile deck's plan from the levels dialog.
const pfShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${pfLevel.level}"]`).click();
  await pfCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, pfLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, pfLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await pfShowLevel(anna);
await pfShowLevel(ben);

// The kinds, from the server.
const pfListing = () => asAnna('profiles');
const pfBefore = await pfListing();
const pfSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
check(
  pfBefore.kinds.length === 11 &&
    pfSame(pfBefore.kinds.find((k) => k.shape === 'tee')?.sizes, ['width', 'depth', 'flange', 'web'].map((name) => ({ name, holds: 'length' }))) &&
    pfSame(pfBefore.kinds.find((k) => k.shape === 'own')?.sizes, [{ name: 'outline', holds: 'corners' }]),
  "the server lists the eleven kinds of profile, each with its sizes: a tee's width, depth, flange and web are lengths, a person's own outline is corners",
);
const pfKinds = pfBefore.kinds.map((k) => k.shape);

// The dialog's form offers those kinds, and a field for each size of the one chosen.
const pfOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackprofiles"]').click();
  await page.waitForSelector(`${manager} [data-key="new-profile-kind"]`);
};
const pfField = (key) => anna.locator(`${manager} [data-key="${key}"]`);
await pfOpenDialog(anna);
if (pfBefore.profiles.length === 0) {
  check((await anna.locator(`${manager} [data-profiles="none"]`).count()) === 1, 'the Profiles dialog says the model has no profiles yet');
}
const pfOffered = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.value));
check(
  pfSame(pfOffered, pfKinds) && pfOffered.length === 11 && pfOffered.includes('own'),
  "its form offers the server's eleven kinds, in the server's order, a person's own outline among them (it is drawn on a sheet)",
);
const pfOfferedWords = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.textContent));
check(
  pfSame(pfOfferedWords, pfKinds.map((word) => pfBefore.kinds.find((k) => k.shape === word).name)) && pfOfferedWords.includes('I section') && pfOfferedWords.includes('Corner angle'),
  "each kind is offered by the name the server gives it, as a person reads it (I section, Corner angle)",
);
await pfField('new-profile-kind').selectOption('tee');
await anna.waitForSelector(`${manager} [data-key="new-profile-size:web"]`);
const pfSizes = await anna.locator(`${manager} [data-new-profile-size]`).evaluateAll((fields) => fields.map((f) => f.dataset.newProfileSize));
check(pfSame(pfSizes, ['width', 'depth', 'flange', 'web']), 'choosing the tee shows a field for each size the server names for it, in its order');

// A tee whose flange is as deep as the tee: refused in the server's words, nothing made.
await pfField('new-profile-name').fill('Deck tee');
for (const [size, value] of [['width', '60 mm'], ['depth', '10 mm'], ['flange', '10 mm'], ['web', '8 mm']]) {
  await pfField(`new-profile-size:${size}`).fill(value);
}
await pfField('new-profile-make').click();
await anna.waitForSelector(`${manager} [data-problem="new-profile"]`);
const pfRefusal = await anna.locator(`${manager} [data-problem="new-profile"]`).textContent();
check(
  /the flange must be thinner than the tee is deep/.test(pfRefusal) && (await pfListing()).profiles.length === pfBefore.profiles.length,
  "a tee whose flange is as deep as the tee is refused in the server's words under the form, and nothing is made",
);
check((await pfField('new-profile-size:width').inputValue()) === '60 mm', 'what she typed stays in the form');

// Its depth put right, with Enter in the field: made.
await pfField('new-profile-size:depth').fill('120 mm');
await pfField('new-profile-size:depth').press('Enter');
const pfOf = (listing) => listing.profiles.find((p) => p.name === 'Deck tee');
const pfTee = pfOf(await until(pfListing, (listing) => pfOf(listing), 'the server lists the tee'));
check(
  pfSame(pfTee.shape, { shape: 'tee', width: '60 mm', depth: '120 mm', flange: '10 mm', web: '8 mm' }) &&
    pfTee.width === '60 mm' &&
    pfTee.depth === '120 mm' &&
    pfTee.corner === false &&
    pfTee.outline.length === 1 &&
    pfTee.outline[0].length === 8,
  'the server lists the tee with its sizes as typed, its box 60 mm by 120 mm and its outline of eight corners',
);
const pfSection = `${manager} section[data-profile="${pfTee.id}"]`;
const pfSize = (name) => `${pfSection} [data-key="profile-size:${pfTee.id}:${name}"]`;
// What a dialog shows of the tee: its name, what it is, its sizes and the path its drawing draws.
const pfShown = (page) =>
  page.evaluate(
    ([section, id]) => {
      const root = document.querySelector(section);
      const value = (key) => root.querySelector(`[data-key="${key}"]`)?.value;
      return {
        name: value(`profile-name:${id}`),
        summary: root.querySelector('[data-profile-summary]')?.textContent,
        sizes: ['width', 'depth', 'flange', 'web'].map((size) => value(`profile-size:${id}:${size}`)),
        path: root.querySelector('[data-profile-drawing] svg path')?.getAttribute('d'),
      };
    },
    [pfSection, pfTee.id],
  );
const pfPath = (profile) => profile.outline.map((ring) => `M${ring.map(([u, v]) => `${u} ${-v}`).join('L')}Z`).join('');
await pfOpenDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(pfSize('web'));
  const shown = await pfShown(page);
  check(
    shown.name === 'Deck tee' && shown.summary === 'Tee, 60 mm by 120 mm' && pfSame(shown.sizes, ['60 mm', '120 mm', '10 mm', '8 mm']),
    `${name}'s dialog shows the tee: its name, what it is and its four sizes`,
  );
  check(shown.path === pfPath(pfTee), "and draws the outline the server gave, corner for corner");
}
check(
  (await pfField('new-profile-name').inputValue()) === '' && (await pfField('new-profile-size:depth').inputValue()) === '',
  "Anna's form is empty again for the next profile",
);
await shot(anna, 'anna-profiles');

// A curtain wall type whose mullions are made from the tee, and a curtain wall of it on the deck.
await pfCloseDialog(anna);
const pfType = {
  type: 'PF-type',
  name: 'Tee mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: { 'interior-vertical': { profile: pfTee.id, material: 'timber-douglas-fir' } },
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), pfType);
await until(() => asAnna('curtain-types'), (view) => view.types.some((t) => t.id === pfType.type), 'the curtain wall type made from the tee is listed');
const pfWall = 'PF-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [pfWall, pfType.type, pfLevel.level],
);
const pfParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(pfParts, [pfWall, 3, 2]);
pass('Anna draws a curtain wall 3 m long whose type has a tee on each line 1 m apart: both pages build its three panels and two tees');
// A build of the wall as text: its body and its finest display, each object's keys in order. On
// the default engine the body is the one box round the whole wall, so a mullion's own shape (a
// tee or a rectangle as deep) shows in the display only.
const pfCanon = (value) =>
  JSON.stringify(value, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : v,
  );
const pfServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${pfWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? pfCanon({ body, display: view.display }) : null;
};
const pfPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, pfWall);
  return built?.body && built.display ? pfCanon(built) : null;
};
// Each page's own build of the wall, its body and its finest display, is the server's, and is not
// `not`: read until it is.
const pfBuiltAsServer = async (not, words) => {
  let built = null;
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    let same = false;
    for (let tries = 0; tries < 300 && !same; tries += 1) {
      const here = await pfPageBuild(page);
      built = await pfServerBuild();
      same = here !== null && here === built && built !== not;
      if (!same) await page.waitForTimeout(200);
    }
    check(same, `${name}'s page builds ${words} as the server does`);
  }
  return built;
};
const pfFirstBody = await pfBuiltAsServer(null, 'the wall with its tees 120 mm deep');

// What is made from the tee, in both dialogs.
const pfUsed = `${pfSection} [data-profile-used] li`;
const pfTypeUse = 'The curtain wall type Tee mullions: its interior vertical mullions';
await pfOpenDialog(anna);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(([used, words]) => [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === words, [pfUsed, pfTypeUse]);
  pass(`${name}'s dialog says what is made from the tee: the type's interior vertical mullions`);
}

// The tee's depth, changed in the dialog: the wall is built again from it, in both pages, and
// Ben's dialog shows that Anna is working on the tee.
await anna.waitForSelector(pfSize('depth'));
await anna.locator(pfSize('depth')).fill('160 mm');
await anna.locator(pfSize('depth')).press('Enter');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.depth === '160 mm', 'the server lists the tee 160 mm deep');
const pfDeeper = (await pfListing()).profiles.find((p) => p.id === pfTee.id);
check(pfDeeper.shape.depth === '160 mm' && pfDeeper.shape.width === '60 mm' && pfDeeper.shape.web === '8 mm', 'Anna changes its depth to 160 mm in the dialog: the server holds it, its other sizes as they were');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(
    ([field, summary]) => document.querySelector(field)?.value === '160 mm' && document.querySelector(summary)?.textContent === 'Tee, 60 mm by 160 mm',
    [pfSize('depth'), `${pfSection} [data-profile-summary]`],
  );
  check((await pfShown(page)).path === pfPath(pfDeeper), `${name}'s dialog shows the tee 160 mm deep and draws its new outline`);
}
const pfSecondBody = await pfBuiltAsServer(pfFirstBody, 'the wall again, with its tees 160 mm deep,');
await ben.waitForFunction(
  ([section, depth]) => document.querySelector(`${section} [data-profile-held]`)?.textContent === 'Anna is working on this.' && document.querySelector(depth)?.disabled === true,
  [pfSection, pfSize('depth')],
);
pass("Ben's dialog says Anna is working on the tee, and its fields are closed to him");
await anna.waitForSelector(`${pfSection} [data-profile-mine]`);
pass("Anna's says she is working on it, and offers to let go");

// She lets go: Ben renames it, and his undo takes the name back.
await anna.locator(`${pfSection} [data-key="profile-letgo:${pfTee.id}"]`).click();
await ben.waitForFunction(
  ([section, name]) => !document.querySelector(`${section} [data-profile-held]`) && document.querySelector(name)?.disabled === false,
  [pfSection, `${pfSection} [data-key="profile-name:${pfTee.id}"]`],
);
await anna.waitForFunction((section) => !document.querySelector(`${section} [data-profile-mine]`), pfSection);
pass("Anna lets go of the tee: Ben's dialog no longer says she is working on it, and its fields are open to him");
await ben.locator(`${pfSection} [data-key="profile-name:${pfTee.id}"]`).fill('Deck tee 160');
await ben.locator(`${pfSection} [data-key="profile-name:${pfTee.id}"]`).press('Enter');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.name === 'Deck tee 160', 'the server lists the tee by its new name');
await anna.waitForFunction(([section, id]) => document.querySelector(`${section} [data-key="profile-name:${id}"]`)?.value === 'Deck tee 160', [pfSection, pfTee.id]);
pass("Ben renames it in his dialog: the server and Anna's dialog show the new name");
await pfCloseDialog(ben);
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.name === 'Deck tee', 'the undo gives the tee its first name back');
await anna.waitForFunction(([section, id]) => document.querySelector(`${section} [data-key="profile-name:${id}"]`)?.value === 'Deck tee', [pfSection, pfTee.id]);
pass("Ben's undo takes the new name back: the server and Anna's dialog show the first");
await pfOpenDialog(ben);
await ben.locator(`${pfSection} [data-key="profile-letgo:${pfTee.id}"]`).click();
await anna.waitForFunction(([section, name]) => !document.querySelector(`${section} [data-profile-held]`) && document.querySelector(name)?.disabled === false, [pfSection, `${pfSection} [data-key="profile-name:${pfTee.id}"]`]);
pass('and he lets go of it, so it is open to Anna again');

// A copy of the tee, changed to a rectangle with its width and depth carried over.
await anna.locator(`${pfSection} [data-key="profile-copy:${pfTee.id}"]`).click();
const pfCopyOf = (listing) => listing.profiles.find((p) => p.name === 'Deck tee copy');
const pfCopy = pfCopyOf(await until(pfListing, (listing) => pfCopyOf(listing), 'the server lists the copy'));
check(pfCopy.id !== pfTee.id && pfSame(pfCopy.shape, pfDeeper.shape) && pfCopy.used.length === 0, 'Anna copies the tee: the server lists "Deck tee copy" of the same shape, nothing made from it');
const pfCopySection = `${manager} section[data-profile="${pfCopy.id}"]`;
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`${pfCopySection} [data-profile-used="none"]`);
  pass(`${name}'s dialog lists the copy, with nothing made from it yet`);
}
await anna.locator(`${pfCopySection} [data-key="profile-kind:${pfCopy.id}"]`).selectOption('rectangle');
await anna.waitForSelector(`${pfCopySection} [data-key="profile-rekind-size:${pfCopy.id}:depth"]`);
const pfCarried = await anna.evaluate(
  ([section, id]) => ['width', 'depth'].map((size) => document.querySelector(`${section} [data-key="profile-rekind-size:${id}:${size}"]`)?.value),
  [pfCopySection, pfCopy.id],
);
check(pfSame(pfCarried, ['60 mm', '160 mm']) && pfSame((await pfListing()).profiles.find((p) => p.id === pfCopy.id).shape, pfDeeper.shape), "picking a rectangle drafts its width and depth, carried over from the tee's, and sends nothing yet");
await anna.locator(`${pfCopySection} [data-key="profile-rekind:${pfCopy.id}"]`).click();
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfCopy.id)?.shape.shape === 'rectangle', 'the server lists the copy as a rectangle');
check(
  pfSame((await pfListing()).profiles.find((p) => p.id === pfCopy.id).shape, { shape: 'rectangle', width: '60 mm', depth: '160 mm' }),
  'Anna changes it to a rectangle: the server holds a rectangle 60 mm by 160 mm',
);
await ben.waitForFunction((summary) => document.querySelector(summary)?.textContent === 'Rectangle, 60 mm by 160 mm', `${pfCopySection} [data-profile-summary]`);
pass("Ben's dialog shows the copy as a rectangle");

// The tee taken out with the copy in its place: the type is made from the copy, in one entry.
await anna.locator(`${pfSection} [data-key="profile-delete:${pfTee.id}"]`).click();
await anna.waitForSelector(`${pfSection} [data-profile-instead]`);
check((await pfListing()).profiles.some((p) => p.id === pfTee.id), 'deleting the tee, which a type is made from, asks for a profile in its place and sends nothing yet');
await anna.locator(`${pfSection} [data-key="profile-instead:${pfTee.id}"]`).selectOption(pfCopy.id);
await anna.locator(`${pfSection} [data-key="profile-delete-instead:${pfTee.id}"]`).click();
const pfAfter = await until(pfListing, (listing) => !listing.profiles.some((p) => p.id === pfTee.id), 'the server takes the tee out');
check(pfSame(pfAfter.profiles.find((p) => p.id === pfCopy.id).used, [pfTypeUse]), "with the copy in its place: the server takes the tee out and makes the type's mullions from the copy");
await ben.waitForFunction(([section, used, words]) => !document.querySelector(section) && [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === words, [pfSection, `${pfCopySection} [data-profile-used] li`, pfTypeUse]);
pass("Ben's dialog no longer lists the tee, and says the type is made from the copy");
const pfRectBody = await pfBuiltAsServer(pfSecondBody, 'the wall again, with rectangles where the tees stood,');

// Her undo puts the tee and the type back.
await pfCloseDialog(anna);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.used.join('|') === pfTypeUse, 'the undo puts the tee back, the type made from it');
await ben.waitForFunction((used) => [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === 'The curtain wall type Tee mullions: its interior vertical mullions', pfUsed);
pass("Anna's undo puts the tee back and the type made from it: the server and Ben's dialog show it");
await pfCloseDialog(ben);
check((await pfBuiltAsServer(pfRectBody, 'the wall again, with its tees,')) === pfSecondBody, 'the wall is as it was built for the deeper tee');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check(await page.evaluate((id) => !window.spare.elements.has(id), pfTee.id), `${name}'s page holds the profile as no element of the plan`);
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the profiles, matches the server's`);
}
console.log("\n   A person's own outline, drawn in the Profiles dialog");
// Covers: app/tools/project/profile-outline.js app/tools/project/profiles.js server/src/profiles.rs
//   crates/construct-profiles/ crates/construct-api/src/cloud/profiles.rs crates/construct-curtain/
//   crates/construct-api/src/cloud/curtains.rs
// A person's own outline, drawn on the sheet in the Profiles dialog. The New profile form offers
// every kind the server lists, the person's own outline among them, and choosing it shows an empty
// sheet. Anna clicks six corners of an ell on it: each lands on a whole millimetre and has its row
// of two fields, and the sheet draws the outline closed. She types corners' places: the server
// reads each as a size is read, `-12.5` and `0.03 m` coming back in its spelling, and words that
// are no length are refused in the server's words with the corner left where it was. She names
// the profile and makes it: the server lists it with her six corners and its box, and both dialogs
// draw it on its own sheet. A new outline started from the ell is the ell's corners; Clear, Undo
// and Redo work on the sheet alone. She drags a corner: only the sheet and the corner's fields are
// drawn again while it moves; she sets the outline, and dragging a corner away and back leaves
// Set outline off. She takes a corner out and sets it again; an outline of two corners is refused
// in the server's words. Two corners typed 12.7 mm and 25.4 mm across, a corner added between
// them lands at 19.05 mm exactly. The sheet zooms by its buttons and by the wheel. A draft not
// sent is kept when the dialog closes, the page asks before it is left, and As it is listed asks
// before letting it go. With no tool drawing corners, the form does not offer an own outline and
// the ell says it is not changed here. A square clicked clockwise away from the middle is set, and
// the draft comes back as the server keeps it, moved to its middle and anticlockwise. A rectangle
// changed to an own outline starts from its own corners. A curtain wall whose mullions are made
// from the outline is built by both pages as the server builds it, body and finest display. Only
// Anna changes anything here.
const owHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await owHome(anna);
await owHome(ben);
const owLevel = { level: 'OW-L', name: 'Outline deck', elevation: '100000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), owLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === owLevel.level), 'the outline deck level is made');
const owCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
const owShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${owLevel.level}"]`).click();
  await owCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, owLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, owLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await owShowLevel(anna);
await owShowLevel(ben);

const owSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const owListing = () => asAnna('profiles');
const owBefore = await owListing();
const owOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackprofiles"]').click();
  await page.waitForSelector(`${manager} [data-key="new-profile-kind"]`);
};
await owOpenDialog(anna);
const owOffered = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.value));
check(
  owSame(owOffered, owBefore.kinds.map((k) => k.shape)) && owOffered.includes('own'),
  "the New profile form offers every kind the server lists, a person's own outline among them",
);

// What a dialog shows of the outline drafted under `key` ('' is the new profile form's).
const owSheet = (key) => `${manager} svg[data-outline-sheet="${key}"]`;
const owDrawn = (page, key) =>
  page.evaluate(
    ([sheet, key]) => {
      const svg = document.querySelector(sheet);
      const root = document.querySelector(`#stack-manage [data-outline="${key}"]`);
      if (!svg || !root) return null;
      return {
        sheet: Number(svg.dataset.sheet),
        view: svg.getAttribute('viewBox'),
        handles: [...svg.querySelectorAll('[data-outline-corner]')].map((c) => [Number(c.getAttribute('cx')), Number(c.getAttribute('cy'))]),
        path: svg.querySelector('[data-outline-path]')?.getAttribute('d') ?? null,
        rows: [...root.querySelectorAll('[data-outline-row]')].map((row) => [...row.querySelectorAll('input')].map((input) => input.value)),
      };
    },
    [owSheet(key), key],
  );
// The place on the screen of a point of the sheet, in millimetres from its middle.
const owAt = async (page, key, [u, v]) => {
  await page.locator(owSheet(key)).scrollIntoViewIfNeeded();
  const found = await boxOf(page.locator(owSheet(key)), 'the sheet');
  const sheet = Number(await page.locator(owSheet(key)).getAttribute('data-sheet'));
  return [found.x + (u / sheet + 0.5) * found.width, found.y + (0.5 - v / sheet) * found.height];
};
const owRows = (corners) => corners.map(([u, v]) => [`${u} mm`, `${v} mm`]);
const owPath = (corners) => `M${corners.map(([u, v]) => `${u} ${-v}`).join('L')}Z`;
const owUntilDrawn = async (page, key, ok, label) => {
  let drawn = null;
  for (let tries = 0; tries < 300; tries += 1) {
    drawn = await owDrawn(page, key);
    if (drawn && ok(drawn)) return drawn;
    await page.waitForTimeout(100);
  }
  // What the sheet showed last, so a wait that ends says how far the outline got.
  throw new Error(`FAILED: ${label} (the sheet shows ${JSON.stringify(drawn && { rows: drawn.rows, sheet: drawn.sheet })})`);
};
const owKey = (page, key) => page.locator(`${manager} [data-key="${key}"]`);
const owType = async (key, text) => {
  await owKey(anna, key).fill(text);
  await owKey(anna, key).press('Enter');
};
// The server's own words for text that is no length, read as the page's corners are.
const owWordsFor = (text) =>
  anna.evaluate(([url, typed]) => fetch(`${url}/profiles/length?typed=${encodeURIComponent(typed)}`).then((r) => r.json()).then((v) => v.error ?? null), [model, text]);

// Her own outline chosen: an empty sheet, 100 mm across.
await owKey(anna, 'new-profile-kind').selectOption('own');
await anna.waitForSelector(owSheet(''));
const owEmpty = await owDrawn(anna, '');
check(
  owEmpty.sheet === 100 && owEmpty.view === '-50 -50 100 100' && owEmpty.handles.length === 0 && owEmpty.rows.length === 0 && owEmpty.path === null,
  'choosing it shows an empty sheet 100 mm across, with no corner yet',
);

// Six corners of an ell, clicked in turn.
const owEll = [[-30, -30], [30, -30], [30, -10], [-10, -10], [-10, 30], [-30, 30]];
for (const [index, corner] of owEll.entries()) {
  const [x, y] = await owAt(anna, '', corner);
  await anna.mouse.click(x, y);
  await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === index + 1, `the sheet has ${index + 1} corners after as many clicks`);
}
const owClicked = await owDrawn(anna, '');
check(
  owSame(owClicked.rows, owRows(owEll)) && owSame(owClicked.handles, owEll.map(([u, v]) => [u, -v])) && owClicked.path === owPath(owEll),
  'Anna clicks six corners of an ell: each lands on a whole millimetre, has its row of two fields, and the sheet draws the outline closed',
);

// Corners' places, typed and read by the server as a size is.
await owType('outline-u::3', '-12.5');
const owTyped = owEll.map(([u, v], i) => (i === 3 || i === 4 ? [-12.5, v] : [u, v]));
await owUntilDrawn(anna, '', (drawn) => drawn.rows[3][0] === '-12.5 mm', "the fourth corner's row shows the server's reading of what she typed");
await owType('outline-u::4', '-12.5 mm');
// The field holds what she typed at once; the draft takes it when the server has read it, and the
// sheet shows it there.
const owExact = await owUntilDrawn(anna, '', (drawn) => drawn.rows[4][0] === '-12.5 mm' && drawn.handles[4][0] === -12.5, "the fifth corner's row shows what she typed, and the sheet draws it there");
check(owSame(owExact.rows, owRows(owTyped)) && owExact.path === owPath(owTyped), 'she types two corners 12.5 mm from the middle: their rows and the sheet show them there');
await owType('outline-u::1', '0.03 m');
await owUntilDrawn(anna, '', (drawn) => drawn.rows[1][0] === '30 mm', "the second corner's row shows 0.03 m as the server spells it");
pass('a place typed in metres is read by the server: 0.03 m is the 30 mm it was, and the corner stays');
await owType('outline-u::4', 'a long way');
const owNewProblem = `${manager} [data-problem="new-profile"]`;
await anna.waitForSelector(owNewProblem);
const owRefusedWords = await owWordsFor('a long way');
check(
  Boolean(owRefusedWords) && (await anna.locator(owNewProblem).textContent()).includes(owRefusedWords) && owSame((await owDrawn(anna, '')).rows, owRows(owTyped)),
  "words that are no length are refused in the server's words under the form, and the corner stays where it was",
);

// Named and made: the server lists it with her corners, and both dialogs draw it on its sheet.
await owKey(anna, 'new-profile-name').fill('Deck ell');
await owKey(anna, 'new-profile-make').click();
const owOf = (listing) => listing.profiles.find((p) => p.name === 'Deck ell');
const owMade = owOf(await until(owListing, (listing) => owOf(listing), 'the server lists the ell'));
check(
  owMade.shape.shape === 'own' && owSame(owMade.shape.outline, owRows(owTyped)) && owMade.width === '60 mm' && owMade.depth === '60 mm' && owMade.outline[0].length === 6,
  'she names it and makes it: the server lists it with her six corners as typed, 60 mm by 60 mm',
);
const owId = owMade.id;
await owOpenDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(owSheet(owId));
  const drawn = await owDrawn(page, owId);
  check(owSame(drawn.rows, owRows(owTyped)) && drawn.path === owPath(owTyped) && drawn.sheet === 100, `${name}'s dialog draws the ell on its own sheet, 100 mm across, with a row for each corner`);
}
const owNew = await owDrawn(anna, '');
check(owNew.rows.length === 0 && (await owKey(anna, 'new-profile-name').inputValue()) === '', "Anna's form is empty again, its sheet too");
check(await owKey(anna, `outline-set:${owId}`).isDisabled(), 'Set outline waits until the outline differs from what is listed');

// A new outline started from the ell's, then cleared, the clearing undone and done again.
const owCount = (await owListing()).profiles.length;
const owEllRing = owMade.outline[0].map(([u, v]) => [`${u / 6400} mm`, `${v / 6400} mm`]);
await owKey(anna, 'outline-from:').selectOption(owId);
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 6, "the form's sheet starts from the ell");
check(owSame((await owDrawn(anna, '')).rows, owEllRing), "a new outline started from the ell is the ell's six corners, as the server lists its outline");
await owKey(anna, 'outline-clear:').click();
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 0, 'Clear takes every corner out');
await owKey(anna, 'outline-undo:').click();
await owUntilDrawn(anna, '', (drawn) => owSame(drawn.rows, owEllRing), 'Undo puts the six corners back');
await owKey(anna, 'outline-redo:').click();
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 0, 'Redo clears them again');
check(
  (await owKey(anna, 'outline-redo:').isDisabled()) && !(await owKey(anna, 'outline-undo:').isDisabled()) && (await owListing()).profiles.length === owCount,
  "Clear, Undo and Redo work on the sheet's draft alone: the corners come back and go again, and nothing is sent",
);

// A corner dragged: only the sheet and its fields are drawn again while it moves; then set.
const owFrom = await owAt(anna, owId, [30, -10]);
const owTo = await owAt(anna, owId, [30, -20]);
await anna.mouse.move(owFrom[0], owFrom[1]);
await anna.mouse.down();
await anna.evaluate((key) => {
  document.querySelector(`#stack-manage [data-key="${key}"]`).dataset.mark = 'kept';
}, `profile-name:${owId}`);
await anna.mouse.move((owFrom[0] + owTo[0]) / 2, (owFrom[1] + owTo[1]) / 2, { steps: 4 });
await anna.mouse.move(owTo[0], owTo[1], { steps: 4 });
const owMidDrag = await anna.evaluate(
  ([name, field, sheet]) => ({
    mark: document.querySelector(`#stack-manage [data-key="${name}"]`)?.dataset.mark ?? null,
    field: document.querySelector(`#stack-manage [data-key="${field}"]`)?.value ?? null,
    handle: Number(document.querySelector(`${sheet} [data-outline-corner="2"]`)?.getAttribute('cy')),
  }),
  [`profile-name:${owId}`, `outline-v:${owId}:2`, owSheet(owId)],
);
await anna.mouse.up();
check(
  owMidDrag.mark === 'kept' && owMidDrag.field === '-20 mm' && owMidDrag.handle === 20,
  "while she drags the third corner the sheet and its two fields follow, and the rest of the dialog is not drawn again",
);
const owDragged = owTyped.map(([u, v], i) => (i === 2 ? [30, -20] : [u, v]));
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)), 'the third corner is where she dragged it');
check((await owListing()).profiles.find((p) => p.id === owId).shape.outline[2][1] === '-10 mm', 'Anna drags the third corner 10 mm down: its row follows, and nothing is sent yet');
await owKey(anna, `outline-set:${owId}`).click();
await until(owListing, (listing) => owSame(listing.profiles.find((p) => p.id === owId).shape.outline, owRows(owDragged)), 'the server holds the dragged outline');
await owUntilDrawn(ben, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)) && drawn.path === owPath(owDragged), "Ben's sheet shows the dragged outline");
pass("Set outline sends it: the server holds the corner where she dragged it, and Ben's sheet shows it");

// A corner dragged away and back: the draft is what is listed, so Set outline stays off.
await anna.waitForFunction((set) => document.querySelector(set)?.disabled === true && window.spare.pending.length === 0, `${manager} [data-key="outline-set:${owId}"]`);
const owCorner0 = await owAt(anna, owId, [-30, -30]);
const owAway = await owAt(anna, owId, [-20, -20]);
const owDragOn = async (from, to) => {
  await anna.mouse.move(from[0], from[1]);
  await anna.mouse.down();
  await anna.mouse.move(to[0], to[1], { steps: 4 });
  await anna.mouse.up();
};
await owDragOn(owCorner0, owAway);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows[0], ['-20 mm', '-20 mm']), 'the first corner is where she dragged it');
await anna.waitForSelector(`${manager} section[data-profile="${owId}"] [data-outline-unsent]`);
check(owSame(await owAt(anna, owId, [-20, -20]), owAway), 'when the dialog says the outline drawn is not set yet, the sheet stays where it was under her pointer');
await owDragOn(owAway, owCorner0);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)), 'the first corner is back where it was');
check(
  (await owKey(anna, `outline-set:${owId}`).isDisabled()) && (await owKey(anna, `outline-again:${owId}`).isDisabled()) && !(await owKey(anna, `outline-undo:${owId}`).isDisabled()),
  'a corner dragged away and back leaves the outline as listed: Set outline and As it is listed stay off, and Undo has both drags',
);

// A corner taken out, then the outline set.
await owKey(anna, `outline-remove:${owId}:3`).click();
const owFive = owDragged.filter((_, i) => i !== 3);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owFive)), 'the sheet has five corners');
await owKey(anna, `outline-set:${owId}`).click();
const owHeld = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === owId).shape.outline.length === 5, 'the server holds five corners')).profiles.find((p) => p.id === owId);
check(owHeld.outline[0].length === 5 && owHeld.width === '60 mm' && owHeld.depth === '60 mm', 'she takes the fourth corner out and sets the outline: the server holds its five corners');
const owKept = owHeld.shape.outline;
await owUntilDrawn(ben, owId, (drawn) => owSame(drawn.rows, owKept), "Ben's sheet shows the five corners");

// Two corners: refused in the server's words; As it is listed asks, then draws it as listed.
await anna.waitForFunction((set) => document.querySelector(set)?.disabled === true && window.spare.pending.length === 0, `${manager} [data-key="outline-set:${owId}"]`);
for (const left of [4, 3, 2]) {
  await owKey(anna, `outline-remove:${owId}:0`).click();
  await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === left, `the sheet has ${left} corners`);
}
await owKey(anna, `outline-set:${owId}`).click();
const owProblem = `${manager} section[data-profile="${owId}"] [data-problem="profile-edit"]`;
await anna.waitForSelector(owProblem);
check(
  /it has 2 corners, and an outline has at least 3/.test(await anna.locator(owProblem).textContent()) &&
    owSame((await owListing()).profiles.find((p) => p.id === owId).shape.outline, owKept),
  "an outline of two corners is refused in the server's words, in the profile's own part, and the server holds it as it was",
);
const owLetGo = async () => {
  await owKey(anna, `outline-again:${owId}`).click();
  await anna.waitForSelector(`${manager} [data-outline-asking]`);
  await owKey(anna, `outline-lose:${owId}`).click();
  await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owKept), 'the draft is let go, and the five corners drawn again');
};
await owKey(anna, `outline-again:${owId}`).click();
await anna.waitForSelector(`${manager} [data-outline-asking]`);
await owKey(anna, `outline-keep:${owId}`).click();
await anna.waitForSelector(`${manager} [data-outline-asking]`, { state: 'detached' });
check((await owDrawn(anna, owId)).rows.length === 2, 'As it is listed asks first: Keep it keeps her two corners');
await owLetGo();
pass('As it is listed asks first, and Lose it draws it again as the server holds it');

// Two corners typed 12.7 mm and 25.4 mm across, and one added between them: on the grid, exactly.
await owType(`outline-u:${owId}:0`, '12.7 mm');
await owUntilDrawn(anna, owId, (drawn) => drawn.rows[0][0] === '12.7 mm' && drawn.handles[0][0] === 12.7, 'the first corner is 12.7 mm across, on the sheet too');
await owType(`outline-u:${owId}:1`, '25.4 mm');
await owUntilDrawn(anna, owId, (drawn) => drawn.rows[1][0] === '25.4 mm' && drawn.handles[1][0] === 25.4, 'the second corner is 25.4 mm across, on the sheet too');
await owKey(anna, `outline-pick:${owId}:0`).click();
await owKey(anna, `outline-add:${owId}`).click();
const owAdded = await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === 6, 'a corner is added');
check(
  owSame(owAdded.rows[1], ['19.05 mm', owKept[0][1]]),
  'Add a corner puts one after the corner picked, halfway to the next on the grid: between 12.7 mm and 25.4 mm it is 19.05 mm exactly',
);

// The sheet zoomed, by its buttons and by the wheel.
const owSheetIs = (across) => owUntilDrawn(anna, owId, (drawn) => drawn.sheet === across, `the sheet is ${across} mm across`);
await owKey(anna, `outline-zoom-out:${owId}`).click();
await owSheetIs(200);
await owKey(anna, `outline-zoom-in:${owId}`).click();
await owSheetIs(100);
check(await owKey(anna, `outline-zoom-in:${owId}`).isDisabled(), 'Zoom out shows 200 mm across and Zoom in 100 mm again, the nearest');
const owMiddle = await owAt(anna, owId, [0, 0]);
await anna.mouse.move(owMiddle[0], owMiddle[1]);
await anna.mouse.wheel(0, 120);
await owSheetIs(200);
await anna.mouse.wheel(0, 120);
const owWide = await owSheetIs(500);
check(owWide.view === '-250 -250 500 500' && owWide.rows.length === 6, 'the wheel over the sheet zooms it out, to 500 mm across, with the same corners drawn smaller');

// A draft not sent: kept when the dialog closes, asked about before the page is left.
await owCloseDialog(anna);
await owOpenDialog(anna);
await anna.waitForSelector(`${manager} section[data-profile="${owId}"] [data-outline-unsent]`);
check(owSame((await owDrawn(anna, owId)).rows, owAdded.rows), 'closing the dialog loses nothing: opened again, the draft is there, saying it is not set');
const owLeaving = () =>
  anna.evaluate(() => {
    const leaving = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(leaving);
    return leaving.defaultPrevented;
  });
check(await owLeaving(), 'leaving the page with a draft not sent is asked about first');
await owLetGo();
check(!(await owLeaving()), 'with the draft let go, the page is left without asking');

// With no tool drawing corners: no own outline is offered, and the ell is not changed here.
const owUndrawn = await anna.evaluate(async (id) => {
  const tool = await import('/tools/project/profiles.js');
  const { renderManage } = await import('/core/dialogs.js');
  const kept = tool.sizeEditors.get('corners');
  tool.sizeEditors.delete('corners');
  renderManage();
  const seen = {
    offered: [...document.querySelectorAll('#stack-manage [data-key="new-profile-kind"] option')].map((o) => o.value),
    kinds: [...document.querySelectorAll(`#stack-manage [data-key="profile-kind:${id}"] option`)].map((o) => o.value),
    undrawn: document.querySelector(`#stack-manage section[data-profile="${id}"] [data-profile-undrawn]`)?.textContent ?? null,
    sheet: Boolean(document.querySelector(`#stack-manage svg[data-outline-sheet="${id}"]`)),
  };
  tool.sizeEditors.set('corners', kept);
  renderManage();
  return seen;
}, owId);
check(
  !owUndrawn.offered.includes('own') && owUndrawn.offered.length === owBefore.kinds.length - 1 && owUndrawn.undrawn === 'Not changed here' && !owUndrawn.sheet && owSame(owUndrawn.kinds.filter((k) => k === 'own'), ['own']),
  'with no tool drawing corners, the form offers every kind but the own outline, and the ell is listed with its corners not changed here',
);
await anna.waitForSelector(owSheet(owId));

// A square clicked clockwise away from the middle: set, and drawn again as the server keeps it.
await owKey(anna, `outline-clear:${owId}`).click();
await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === 0, "the ell's sheet is cleared");
const owClockwise = [[0, 0], [0, 20], [40, 20], [40, 0]];
for (const [index, corner] of owClockwise.entries()) {
  const [x, y] = await owAt(anna, owId, corner);
  await anna.mouse.click(x, y);
  await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === index + 1, `the cleared sheet has ${index + 1} corners`);
}
await owKey(anna, `outline-set:${owId}`).click();
const owSquare = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === owId).shape.outline.length === 4, 'the server holds the square')).profiles.find((p) => p.id === owId);
const owMoved = owRows([[-20, -10], [-20, 10], [20, 10], [20, -10]]);
const owTwice = (ring) => ring.reduce((sum, [u, v], n) => sum + u * ring[(n + 1) % ring.length][1] - ring[(n + 1) % ring.length][0] * v, 0);
check(
  !owSame(owSquare.shape.outline, owRows(owClockwise)) &&
    owSame([...owSquare.shape.outline].sort(), [...owMoved].sort()) &&
    owTwice(owSquare.outline[0]) > 0 &&
    owSquare.width === '40 mm' && owSquare.depth === '20 mm',
  'a square clicked clockwise away from the middle is kept by the server about its middle and anticlockwise',
);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owSquare.shape.outline), "the draft is drawn again as the server keeps it");
check(await owKey(anna, `outline-set:${owId}`).isDisabled(), "after Set outline the sheet shows the server's outline, moved and turned the other way, and Set outline is off again");

// A rectangle changed to an own outline starts from its own corners.
const owCopySection = `${manager} section[data-profile="${pfCopy.id}"]`;
await anna.locator(`${owCopySection} [data-key="profile-kind:${pfCopy.id}"]`).selectOption('own');
await anna.waitForSelector(owSheet(`kind:${pfCopy.id}`));
const owRectangle = (await owListing()).profiles.find((p) => p.id === pfCopy.id);
const owStart = owRectangle.outline[0].map(([u, v]) => [`${u / 6400} mm`, `${v / 6400} mm`]);
check(
  owSame((await owDrawn(anna, `kind:${pfCopy.id}`)).rows, owStart) && owRectangle.shape.shape === 'rectangle',
  "picking an own outline for the rectangle copy drafts its four corners, the rectangle's own, and sends nothing yet",
);
await anna.locator(`${owCopySection} [data-key="profile-rekind:${pfCopy.id}"]`).click();
const owNowOwn = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === pfCopy.id)?.shape.shape === 'own', 'the server holds the copy as an own outline')).profiles.find((p) => p.id === pfCopy.id);
check(owSame(owNowOwn.shape.outline, owStart) && owNowOwn.width === '60 mm' && owNowOwn.depth === '160 mm', 'changed to an own outline, the copy keeps the rectangle\'s corners, 60 mm by 160 mm');
await anna.waitForSelector(owSheet(pfCopy.id));
check(!(await owLeaving()), 'no draft is left unsent');
await shot(anna, 'anna-outline');
await owCloseDialog(anna);
await owCloseDialog(ben);

// A curtain wall whose mullions are made from the outline: both pages build it as the server does.
const owCurtainType = {
  type: 'OW-type',
  name: 'Ell mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: { 'interior-vertical': { profile: owId, material: 'timber-douglas-fir' } },
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), owCurtainType);
await until(() => asAnna('curtain-types'), (view) => view.types.some((t) => t.id === owCurtainType.type), 'the curtain wall type made from the outline is listed');
const owWall = 'OW-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [owWall, owCurtainType.type, owLevel.level],
);
const owParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(owParts, [owWall, 3, 2]);
// The server's build and each page's own, the body and the finest display, as the profiles section compares them.
const owServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${owWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? pfCanon({ body, display: view.display }) : null;
};
const owPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, owWall);
  return built?.body && built.display ? pfCanon(built) : null;
};
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  let same = false;
  for (let tries = 0; tries < 300 && !same; tries += 1) {
    const here = await owPageBuild(page);
    same = here !== null && here === (await owServerBuild());
    if (!same) await page.waitForTimeout(200);
  }
  check(same, `${name}'s page builds a curtain wall whose two mullions are made from the outline as the server does, its body and its finest display`);
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the outline, matches the server's`);
}
console.log('\n   Mullions of a curtain wall type, picked in a dialog');
// Covers: app/tools/architecture/curtain-mullions.js app/tools/project/profiles.js
//   server/src/profiles.rs crates/construct-api/src/cloud/curtains.rs crates/construct-curtain/
//   crates/construct-profiles/ crates/construct-regen/src/curtain_corners.rs
// What a curtain wall or sloped glazing type's mullions are made of, picked in a dialog. Anna has a
// box profile and a corner profile, a curtain wall type with no mullions and a curtain wall of it
// on a level of her own (the mullion deck, 95 m up, clear ground whatever the sections before
// drew), and a sloped glazing type with none. The Mullions button stands in the Manage tab's
// Profiles panel whatever order the two tools register in. Her Mullions dialog lists the curtain
// wall type with its six places, each offering none, a rectangle and the model's profiles as the
// server lists them. She picks the box for the vertical lines: the server holds the type with that
// place made from the profile, and both pages build the wall's two box mullions as the server does.
// The corner profile there is refused in the server's words in the type's own part, and the picker
// shows the box again. A rectangle there takes the box's width and depth; she narrows it, moves it
// across the wall and changes its material, each held by the server. Each border is its own: a
// rectangle at the start alone is the server's default mullion there with none at the end; at the
// end too, the two are listed as one pair; the end narrowed, each on its own again; the foot alone
// with none at the head; then none at each again. The sloped glazing type is listed with the same
// six places in a face's words: a rectangle on its eaves alone is held, and a profile there refused
// in the server's words. Ben's dialog follows each change. Only Anna changes anything here.
const muHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await muHome(anna);
await muHome(ben);

// The Mullions button is in the Profiles panel, after the Profiles button, the panel found by its
// ID: the two tools' ribbons give the same panel in either order.
const muRibbon = await anna.evaluate(async () => {
  const { entries } = await import('/core/registry.js');
  const mine = entries('ribbons').filter((entry) => entry.id === 'profiles' || entry.id === 'mullions');
  const built = (order) => {
    const config = { tabs: [{ id: 'man', panels: [] }] };
    for (const entry of order) entry.ribbon(config);
    return config.tabs[0].panels.map((panel) => [panel.id ?? null, panel.label, panel.items.map((item) => item.act)]);
  };
  return [mine.length, built(mine), built([...mine].reverse())];
});
const muPanel = [['profiles', 'Profiles', ['stackprofiles', 'stackmullions']]];
check(
  muRibbon[0] === 2 && JSON.stringify(muRibbon[1]) === JSON.stringify(muPanel) && JSON.stringify(muRibbon[2]) === JSON.stringify(muPanel),
  `the Profiles and Mullions buttons stand in one Profiles panel, found by its ID, in either order the tools register (${JSON.stringify(muRibbon)})`,
);

const muLevel = { level: 'MU-L', name: 'Mullion deck', elevation: '95000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), muLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === muLevel.level), 'the mullion deck level is made');
const muCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
const muShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${muLevel.level}"]`).click();
  await muCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, muLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, muLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await muShowLevel(anna);
await muShowLevel(ben);

// Her profiles, her type with no mullions, a curtain wall of it, and her sloped glazing type.
const muBox = { profile: 'MU-box', name: 'Deck box', shape: { shape: 'box', width: '80 mm', depth: '80 mm', wall: '5 mm' } };
const muCorner = { profile: 'MU-corner', name: 'Deck corner', shape: { shape: 'corner-angle', width: '100 mm', depth: '100 mm', thickness: '10 mm' } };
for (const profile of [muBox, muCorner]) await anna.evaluate((args) => window.spare.edit('profile.create', args), profile);
const muProfiles = await until(
  () => asAnna('profiles'),
  (listing) => [muBox, muCorner].every((made) => listing.profiles.some((p) => p.id === made.profile)),
  'the box and the corner profile are listed',
);
const muType = {
  type: 'MU-type',
  name: 'Picked mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: {},
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), muType);
const muListed = (view) => view.types.find((t) => t.id === muType.type);
const muTypes = await until(() => asAnna('curtain-types'), (view) => muListed(view), 'the curtain wall type with no mullions is listed');
const muGlazing = {
  type: 'MU-glazing',
  name: 'Picked glazing',
  sloped: true,
  spec: {
    vertical: { layout: 'spacing', spacing: '1200 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: {},
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), muGlazing);
const muGlazingListed = (view) => view.types.find((t) => t.id === muGlazing.type)?.glazing ?? null;
await until(() => asAnna('roof-types'), (view) => muGlazingListed(view), 'the sloped glazing type with no mullions is listed');
const muWall = 'MU-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [muWall, muType.type, muLevel.level],
);
const muParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 0]);
// A build of the wall as text: its body and its finest display, each object's keys in order. On
// the default engine the body is the one box round the whole wall, so a mullion's own shape (a
// box's walls or a rectangle, its width, its material) shows in the display only.
const muCanon = (value) =>
  JSON.stringify(value, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : v,
  );
const muServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${muWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? muCanon({ body, display: view.display }) : null;
};
const muPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, muWall);
  return built?.body && built.display ? muCanon(built) : null;
};
// Each page's own build of the wall, its body and its finest display, is the server's, and is not
// `not`: read until it is.
const muBuiltAsServer = async (not, words) => {
  let built = null;
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    let same = false;
    for (let tries = 0; tries < 300 && !same; tries += 1) {
      const here = await muPageBuild(page);
      built = await muServerBuild();
      same = here !== null && here === built && built !== not;
      if (!same) await page.waitForTimeout(200);
    }
    check(same, `${name}'s page builds ${words} as the server does`);
  }
  return built;
};
const muBare = await muBuiltAsServer(null, 'the wall of three panels and no mullions');

// The dialog: the type's six places, each offering none, a rectangle and the model's profiles.
const muSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const muSection = `${manager} section[data-mullion-type="${muType.type}"]`;
const muKey = (what, place, type = muType.type) => `${manager} section[data-mullion-type="${type}"] [data-key="mullion-${what}:${type}:${place}"]`;
const muOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackmullions"]').click();
  await page.waitForSelector(muKey('made', 'border-head'));
};
await muOpenDialog(anna);
await muOpenDialog(ben);
const muPlaces = ['interior-vertical', 'interior-horizontal', 'border-start', 'border-end', 'border-foot', 'border-head'];
const muMade = (page, type = muType.type) =>
  page.evaluate(
    ([places, id, manage]) => places.map((place) => document.querySelector(`${manage} section[data-mullion-type="${id}"] [data-key="mullion-made:${id}:${place}"]`)?.value),
    [muPlaces, type, manager],
  );
check(muSame(await muMade(anna), Array(6).fill('none')), "Anna's Mullions dialog lists her type with its six places, each with no mullion");
const muOffered = await anna.locator(`${muKey('made', 'interior-vertical')} option`).evaluateAll((options) => options.map((o) => [o.value, o.textContent]));
check(
  muSame(
    muOffered,
    [['none', 'None'], ['rectangle', 'A rectangle'], ...muProfiles.profiles.map((p) => [`profile:${p.id}`, `${p.name}${p.corner ? ', for a corner' : ''}`])],
  ) &&
    muOffered.some(([value, words]) => value === 'profile:MU-box' && words === 'Deck box') &&
    muOffered.some(([value, words]) => value === 'profile:MU-corner' && words === 'Deck corner, for a corner'),
  "each place offers none, a rectangle and the model's profiles as the server lists them, a corner profile said to be one",
);

// What the server holds at a place of the type: a pair it lists once stands at both its places.
const muPair = { 'border-start': 'border-vertical', 'border-end': 'border-vertical', 'border-foot': 'border-horizontal', 'border-head': 'border-horizontal' };
const muAt = (mullions, place) => mullions[place] ?? mullions[muPair[place]] ?? null;
const muListedMullions = async () => muListed(await asAnna('curtain-types')).spec.mullions;
const muHeld = async (place) => muAt(await muListedMullions(), place);
const muUntilHeld = (place, ok, label) => until(() => muHeld(place), ok, label);
const muDefault = (place) => muTypes.defaults.map((d) => muAt(d.spec.mullions ?? {}, place)).find((s) => s?.width);
// Anna's page has sent everything and her dialog shows `value` at the place: the listing it
// changes from next is the server's after her last change.
const muSettled = (place, value, what = 'made') =>
  anna.waitForFunction(([field, want]) => document.querySelector(field)?.value === want && window.spare.pending.length === 0, [muKey(what, place), value]);

// The box, picked for the vertical lines.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('profile:MU-box');
const muBoxed = await muUntilHeld('interior-vertical', (held) => held?.profile === 'MU-box', 'the server holds the vertical lines made from the box');
check(
  muSame(muBoxed, { profile: 'MU-box', offset: '0 mm', material: muDefault('interior-vertical').material }),
  "Anna picks the box for the vertical lines: the server holds that place made from it, of the default mullion's material",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 2]);
const muWithBoxes = await muBuiltAsServer(muBare, 'the wall again, with a box mullion on each of its two lines,');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((made) => document.querySelector(made)?.value === 'profile:MU-box', muKey('made', 'interior-vertical'));
  const shown = await page.evaluate(
    (section) => {
      const root = document.querySelector(`${section} table[data-mullion-place="interior-vertical"]`);
      return { box: root.querySelector('[data-mullion-box]')?.textContent, path: root.querySelector('[data-mullion-drawing] svg path')?.getAttribute('d') };
    },
    muSection,
  );
  const outline = muProfiles.profiles.find((p) => p.id === 'MU-box').outline;
  check(
    shown.box === '80 mm by 80 mm' && shown.path === outline.map((ring) => `M${ring.map(([u, v]) => `${u} ${-v}`).join('L')}Z`).join(''),
    `${name}'s dialog shows the place made from the box, with its box and a drawing of its outline`,
  );
}

// The corner profile there: refused in the server's words, and the picker shows the box again.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('profile:MU-corner');
await anna.waitForSelector(`${muSection} [data-problem="mullion-edit"]`);
const muRefusal = await anna.locator(`${muSection} [data-problem="mullion-edit"]`).textContent();
check(
  /is a corner profile: it stands where a curtain wall ends, on its start border or its end border mullions/.test(muRefusal) &&
    muSame(await muHeld('interior-vertical'), muBoxed),
  "the corner profile on the vertical lines is refused in the server's words, in the type's own part, and the type is as it was",
);
await muSettled('interior-vertical', 'profile:MU-box');
pass('and the picker shows the box again');

// A rectangle there: the box's width and depth.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('rectangle');
const muRect = await muUntilHeld('interior-vertical', (held) => held?.width, 'the server holds the vertical lines as a rectangle');
check(
  muSame(muRect, { width: '80 mm', depth: '80 mm', offset: '0 mm', material: muBoxed.material }),
  "a rectangle there takes the box's width and depth, its offset and material kept",
);
const muRectBuilt = await muBuiltAsServer(muWithBoxes, 'the wall again, with a rectangle on each line,');

// Its width, its offset and its material, each changed in its field.
await anna.waitForSelector(muKey('width', 'interior-vertical'));
await anna.locator(muKey('width', 'interior-vertical')).fill('50 mm');
await anna.locator(muKey('width', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.width === '50 mm' && held.depth === '80 mm', 'the server holds the rectangle 50 mm wide');
await muSettled('interior-vertical', '50 mm', 'width');
await anna.locator(muKey('offset', 'interior-vertical')).fill('20 mm');
await anna.locator(muKey('offset', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.offset === '20 mm' && held.width === '50 mm', 'the server holds the rectangle 20 mm across the wall');
const muOther = muTypes.materials.find((mat) => mat.id !== muBoxed.material).id;
await muSettled('interior-vertical', '20 mm', 'offset');
await anna.locator(muKey('material', 'interior-vertical')).selectOption(muOther);
const muChanged = await muUntilHeld('interior-vertical', (held) => held?.material === muOther, 'the server holds the rectangle of the other material');
check(
  muSame(muChanged, { width: '50 mm', depth: '80 mm', offset: '20 mm', material: muOther }),
  'Anna narrows it to 50 mm, moves it 20 mm across the wall and changes its material: the server holds each, the rest as it was',
);
await ben.waitForFunction(
  ([width, offset, material, other]) =>
    document.querySelector(width)?.value === '50 mm' && document.querySelector(offset)?.value === '20 mm' && document.querySelector(material)?.value === other,
  [muKey('width', 'interior-vertical'), muKey('offset', 'interior-vertical'), muKey('material', 'interior-vertical'), muOther],
);
pass("Ben's dialog shows the rectangle as she left it");
const muNarrow = await muBuiltAsServer(muRectBuilt, 'the wall again, with its narrower rectangles moved across it,');
await muSettled('interior-vertical', muOther, 'material');

// Each border is its own. A rectangle at the start alone, where nothing stood: the server's default
// mullion for that place, and none at the end.
const muEndDefault = muDefault('border-start');
const muDefaultRect = muEndDefault && { width: muEndDefault.width, depth: muEndDefault.depth, offset: '0 mm', material: muEndDefault.material };
await anna.locator(muKey('made', 'border-start')).selectOption('rectangle');
await muUntilHeld('border-start', (held) => held?.width, 'the server holds a rectangle at the start');
const muStartOnly = await muListedMullions();
check(
  muDefaultRect && muSame(muStartOnly['border-start'], muDefaultRect) && !('border-end' in muStartOnly) && !('border-vertical' in muStartOnly),
  "a rectangle at the start, where nothing stood, is the server's default mullion there, listed at the start alone, with none at the end",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 3]);
const muStarted = await muBuiltAsServer(muNarrow, 'the wall again, with a mullion at its start and none at its end,');
await muSettled('border-start', 'rectangle');
check(muSame(await muMade(anna), ['rectangle', 'none', 'rectangle', 'none', 'none', 'none']), "Anna's dialog shows the start's rectangle and nothing at the end");

// A rectangle at the end too: the two alike, listed as one pair.
await anna.locator(muKey('made', 'border-end')).selectOption('rectangle');
await until(muListedMullions, (m) => m['border-vertical'], 'the server lists the two ends as one pair');
const muBothEnds = await muListedMullions();
check(
  muSame(muBothEnds['border-vertical'], muDefaultRect) && !('border-start' in muBothEnds) && !('border-end' in muBothEnds),
  'a rectangle at the end too: the two ends alike, the server lists them as one pair',
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 4]);
const muFramed = await muBuiltAsServer(muStarted, 'the wall again, with a mullion at each end,');
await muSettled('border-end', 'rectangle');

// The end narrowed: each on its own again, the start as it was.
await anna.waitForSelector(muKey('width', 'border-end'));
await anna.locator(muKey('width', 'border-end')).fill('40 mm');
await anna.locator(muKey('width', 'border-end')).press('Enter');
await until(muListedMullions, (m) => m['border-end']?.width === '40 mm', 'the server holds the end 40 mm wide');
const muNarrowEnd = await muListedMullions();
check(
  muSame(muNarrowEnd['border-start'], muDefaultRect) && muSame(muNarrowEnd['border-end'], { ...muDefaultRect, width: '40 mm' }) && !('border-vertical' in muNarrowEnd),
  'Anna narrows the end to 40 mm: the server holds each end on its own, the start as it was',
);
await ben.waitForFunction(
  ([start, end, was]) => document.querySelector(start)?.value === was && document.querySelector(end)?.value === '40 mm',
  [muKey('width', 'border-start'), muKey('width', 'border-end'), muDefaultRect.width],
);
pass("Ben's dialog shows the start's width as it was and the end's 40 mm");
const muEnds = await muBuiltAsServer(muFramed, 'the wall again, with its narrower end mullion,');
await muSettled('border-end', '40 mm', 'width');

// A rectangle at the foot alone: none at the head.
await anna.locator(muKey('made', 'border-foot')).selectOption('rectangle');
await until(muListedMullions, (m) => m['border-foot']?.width, 'the server holds a rectangle at the foot');
const muFooted = await muListedMullions();
check(
  muSame(muFooted['border-foot'], { width: muDefault('border-foot').width, depth: muDefault('border-foot').depth, offset: '0 mm', material: muDefault('border-foot').material }) &&
    !('border-head' in muFooted) &&
    !('border-horizontal' in muFooted),
  "a rectangle at the foot alone is the server's default there, with none at the head",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 7]);
const muFoot = await muBuiltAsServer(muEnds, 'the wall again, with a mullion along its foot under each panel and none at its head,');
await muSettled('border-foot', 'rectangle');

// None at the start, the end and the foot: taken away again, one at a time.
for (const place of ['border-start', 'border-end', 'border-foot']) {
  await anna.locator(muKey('made', place)).selectOption('none');
  await muUntilHeld(place, (held) => held === null, `the server holds no mullion at the ${place.slice('border-'.length)}`);
  await muSettled(place, 'none');
}
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 2]);
await muBuiltAsServer(muFoot, 'the wall again, with no border mullion,');
await ben.waitForFunction(
  (fields) => fields.every((field) => document.querySelector(field)?.value === 'none'),
  ['border-start', 'border-end', 'border-foot', 'border-head'].map((place) => muKey('made', place)),
);
pass("none at the start, the end and the foot takes each away again: the server holds none there, and Ben's dialog shows none");
check(muSame(await muMade(anna), ['rectangle', 'none', 'none', 'none', 'none', 'none']), "Anna's dialog shows the type as the server holds it: a rectangle on the vertical lines and nothing else");

// The sloped glazing type: the same six places, in a face's words.
const muGlazingSection = `${manager} section[data-mullion-type="${muGlazing.type}"][data-mullion-kind="glazing"]`;
await anna.waitForSelector(muGlazingSection);
const muGlazingWords = await anna.locator(`${muGlazingSection} .lbl`).allTextContents();
check(
  muSame(await muMade(anna, muGlazing.type), Array(6).fill('none')) &&
    muSame(muGlazingWords, ['On the bars up the slope', 'On the transoms along the slope', "On a verge at the eaves' start", "On a verge at the eaves' end", 'On the eaves', 'On the ridge, the hips and any other edge']),
  "the sloped glazing type is listed with the same six places, in a face's words, each with no mullion",
);
const muGlazingHeld = async () => (await asAnna('roof-types')).types.find((t) => t.id === muGlazing.type).glazing.mullions;
await anna.locator(muKey('made', 'border-foot', muGlazing.type)).selectOption('rectangle');
await until(muGlazingHeld, (m) => m['border-foot']?.width, 'the server holds a rectangle on the glazing\'s eaves');
const muEaves = await muGlazingHeld();
check(
  muSame(muEaves['border-foot'], { width: muDefault('border-foot').width, depth: muDefault('border-foot').depth, offset: '0 mm', material: muDefault('border-foot').material }) &&
    !('border-head' in muEaves),
  "a rectangle on the sloped glazing type's eaves alone: the server holds it there and none on its ridge and hips",
);
await ben.waitForFunction((made) => document.querySelector(made)?.value === 'rectangle', muKey('made', 'border-foot', muGlazing.type));
pass("Ben's dialog shows the glazing's eaves made of a rectangle");
await anna.waitForFunction(
  (made) => document.querySelector(made)?.value === 'rectangle' && window.spare.pending.length === 0,
  muKey('made', 'border-foot', muGlazing.type),
);
await anna.locator(muKey('made', 'border-foot', muGlazing.type)).selectOption('profile:MU-box');
await anna.waitForSelector(`${muGlazingSection} [data-problem="mullion-edit"]`);
const muGlazingRefusal = await anna.locator(`${muGlazingSection} [data-problem="mullion-edit"]`).textContent();
check(
  /take rectangular mullions for now/.test(muGlazingRefusal) && muSame(await muGlazingHeld(), muEaves),
  "the box on the glazing's eaves is refused in the server's words, in the type's own part, and the type is as it was",
);
await shot(anna, 'anna-mullions');
await muCloseDialog(anna);
await muCloseDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the mullions, matches the server's`);
}
await browser.close();
console.log('\nThe browser checks passed.');
