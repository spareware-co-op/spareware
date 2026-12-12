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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:curtain"]');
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
// The wall must be 6000 mm long exactly (Storefront makes the fewest equal panels none wider than
// 1.2 m, and the panel swapped below starts at 1200 mm): a free click lands where the pointer is, so
// she draws it from one crossing of grid lines the server puts there to the next, 6000 mm apart,
// each end snapped onto a crossing, as an architect would (a point on a lone grid line is not a
// snap without a last point: Nearest is off by default); the grid lines go again once it is drawn.
const cwGrids = [
  ['G-cw0', 'CW0', [0, 8000], [0, 12000]],
  ['G-cw6', 'CW6', [6000, 8000], [6000, 12000]],
  ['G-cwa', 'CWA', [-2000, 10000], [8000, 10000]],
];
await anna.evaluate((grids) => {
  for (const [grid, name, [x0, y0], [x1, y1]] of grids) window.spare.edit('grid.create', { grid, name, x0: `${x0} mm`, y0: `${y0} mm`, x1: `${x1} mm`, y1: `${y1} mm` });
}, cwGrids);
await anna.waitForFunction((grids) => window.spare.pending.length === 0 && grids.every(([grid]) => document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), cwGrids);
const cwMark = (page = anna) =>
  page.evaluate(() => {
    const mark = document.querySelector('#pv-canvas g.snap-mark');
    return mark ? `${mark.dataset.snap} at ${mark.dataset.at}` : 'no snap mark';
  });
const cwFrom = await onPlan(anna, 0, 10000);
const cwTo = await onPlan(anna, 6000, 10000);
// Each end is clicked zoomed in about it (a pixel 3 mm or less), so the snaps' reach, ten pixels,
// holds the crossing and nothing else: at the plan's zoom a point of whatever is under the pointer
// (the hovered element's points come first) can be within reach of it. The pan brings the point to
// the pane's middle first, so zooming in keeps it on the plan; zoom and pan are undone after.
const cwPixel = (page = anna) => page.evaluate(() => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a));
const cwMiddleDrag = async (from, to, page = anna) => {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down({ button: 'middle' });
  await page.mouse.move(to.x, to.y, { steps: 8 });
  await page.mouse.up({ button: 'middle' });
};
const cwClickZoomed = async ([x, y], page = anna) => {
  // Off the field typed in last (the height), as a person's move to the plan is.
  await page.evaluate(() => document.activeElement?.blur());
  const pane = await page.locator('#pv-canvas').boundingBox();
  const middle = { x: pane.x + pane.width / 2, y: pane.y + pane.height / 2 };
  const from = await onPlan(page, x, y);
  await cwMiddleDrag(from, middle, page);
  let at = await onPlan(page, x, y);
  await page.mouse.move(at.x, at.y);
  let notches = 0;
  while ((await cwPixel(page)) > 3 && notches < 40) {
    const was = await cwPixel(page);
    await page.mouse.wheel(0, -100);
    await page.waitForFunction((before) => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a) < before, was);
    notches += 1;
  }
  at = await onPlan(page, x, y);
  await page.mouse.move(at.x + 3, at.y + 3);
  await page.mouse.move(at.x, at.y, { steps: 3 });
  await page.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
  const mark = await cwMark(page);
  await page.mouse.click(at.x, at.y);
  cwSaid.push(
    await page.evaluate(
      ([m]) => `snap ${m}; after the click tool ${S.tool}, first point ${JSON.stringify(S.pend)}, notice "${document.getElementById('toast-m')?.textContent ?? ''}"`,
      [mark],
    ),
  );
  for (let i = 0; i < notches; i += 1) {
    const was = await cwPixel(page);
    await page.mouse.wheel(0, 100);
    await page.waitForFunction((before) => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a) > before, was);
  }
  await cwMiddleDrag(middle, from, page);
  return mark;
};
const cwSaid = [];
const cwMarkFrom = await cwClickZoomed([0, 10000]);
const cwMarkTo = await cwClickZoomed([6000, 10000]);
const cwOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'curtain' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cwOf, cwKnown).catch(async () => {
  const held = await anna.evaluate((known) => ({
    refusal: document.querySelector('#pv-side [data-problem="curtain-draw"]')?.textContent ?? '',
    pending: window.spare.pending.map((e) => e.cmd),
    annaHas: [...window.spare.elements.values()].some((p) => p.el.kind === 'curtain' && !known.includes(p.el.id)),
    step: window.spare.steps.undo?.cmd ?? null,
  }), cwKnown);
  check(false, `the curtain wall Anna draws is in Ben's browser (${cwSaid.join(' | ')}; Anna's page: ${JSON.stringify(held)})`);
});
const cwId = await ben.evaluate(cwOf, cwKnown);
await anna.keyboard.press('Escape');
await anna.evaluate((grids) => {
  for (const [grid] of grids) window.spare.edit('grid.delete', { grid });
}, cwGrids);
await ben.waitForFunction((grids) => grids.every(([grid]) => !document.querySelector(`#pv-canvas g.datum[data-datum="${grid}"]`)), cwGrids);
const cwParts = ([id, what, count]) =>
  document.querySelectorAll(`g.element[data-id="${id}"] polygon.part[data-function${what}]`).length === count;
const cwGlazed = (id, count) => [id, '="panel.glazed"', count];
const cwPanels = async () => Number.parseInt((await asAnna(`parameters/${cwId}`)).parameters.find((p) => p.id === 'curtain.panels')?.shown, 10);
// What the clicks snapped to and the line the server stores, said before the count is read.
const cwLine = await ben.evaluate((id) => JSON.stringify(window.spare.elements.get(id).el.recipe.args).slice(0, 400), cwId);
console.log(`      the first click showed ${cwMarkFrom}, the second ${cwMarkTo}; the curtain wall's stored arguments: ${cwLine}`);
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
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const cwWallKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
// Each point clicked as the pointer comes to it, once the page marks the snap there; what each click
// did is said if the wall does not come.
// The zoomed clicks above leave the plan where the last pan put it: zoom to fit first, by the plan's
// own button, so every point this part clicks is on the plan.
await anna.click('.rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForTimeout(300);
const cwWallSaid = [];
for (const [x, y] of [[7000, 10300], [11000, 10300]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.move(at.x, at.y, { steps: 3 });
  await anna.waitForFunction(() => document.querySelector('#pv-canvas g.snap-mark'), null, { timeout: 2000 }).catch(() => null);
  const mark = await cwMark();
  await anna.mouse.click(at.x, at.y);
  cwWallSaid.push(await anna.evaluate(([m]) => `snap ${m}; tool ${S.tool}, first point ${JSON.stringify(S.pend)}`, [mark]));
}
const cwWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(cwWallOf, cwWallKnown).catch(async () => {
  const held = await anna.evaluate(() => ({
    refusal: document.querySelector('#pv-side [data-problem]')?.textContent ?? '',
    notice: document.getElementById('toast-m')?.textContent ?? '',
    pending: window.spare.pending.map((e) => e.cmd),
    step: window.spare.steps.undo?.cmd ?? null,
  }));
  check(false, `Anna's wall reaches Ben's browser (${cwWallSaid.join(' | ')}; her page: ${JSON.stringify(held)})`);
});
const cwWall = await ben.evaluate(cwWallOf, cwWallKnown);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:curtain"]');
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

