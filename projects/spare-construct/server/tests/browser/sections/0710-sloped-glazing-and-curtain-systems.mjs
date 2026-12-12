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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:roof"]');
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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
// This section draws its walls one at a time: Chain, on by default (piece A243), is turned off.
await anna.evaluate(() => { window.spare.wallTool.chain = false; });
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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:curtain"]');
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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:curtain"]');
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
  if (!(await anna.evaluate(sgFacing))) await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:curtain"]');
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

