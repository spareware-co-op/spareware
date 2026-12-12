console.log("\n   A wall's layers run past its top and base");
// Covers: app/tools/architecture/wall-type.js app/tools/architecture/wall-constraints.js
//   app/tools/architecture/wall-shape.js app/connect.css crates/construct-api/src/cloud/walls/reach.rs
//   crates/construct-api/src/cloud/walls.rs crates/construct-walls/src/layer.rs
//   crates/construct-walls/src/stored.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/kernel/layered.rs
//   crates/construct-regen/src/stand_in.rs
// The other program's extending layers (read in it, 2027, 12 Dec 2026; construct-standard 02-walls):
// the Concrete 200 wall's Constraints have Base Extension Distance after Base Offset and Top
// Extension Distance after Top Offset, both 0 and greyed while no layer of its type is unlocked.
// Anna opens Edit Type and Edit Assembly: Modify is greyed. "<< Preview" opens the preview in plan;
// Modify stays greyed until the view is the section. Modify on, no row is chosen and Insert is
// greyed. She zooms the section in with the wheel at the exterior finish's top edge, picks it: a
// padlock shows, closed; a click opens it. The same at the interior finish's bottom edge. OK and OK:
// the server's type has the finish unlocked at its top and the other at its bottom, and both
// distances can be typed. Top Extension Distance 400: in both browsers the wall's box is 400 higher;
// Base Extension Distance -300: 300 lower too. In a section across the wall (the kernel's run only,
// the stand-in draws no sections) an arrow stands over each finish, at its own top and at its own
// bottom; the top one dragged up about 200 makes the distance about 600. Undos leave the wall and its
// type as they were, in both browsers.
const extWallAsItWas = await recordOn(anna, layeredId);
const extTypeId = JSON.parse(extWallAsItWas).props['@type'];
const extTypeAsItWas = JSON.stringify((await asAnna('wall-types')).types.find((t) => t.id === extTypeId));
const extRows = `#pv-side [data-wall-constraints="${layeredId}"]`;
const extField = (name) => anna.locator(`${extRows} [data-key="wallcon-${name}:${layeredId}"]`);
const extSpan = (page) =>
  page.evaluate((w) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b ? [b.min[2], b.max[2]] : null;
  }, layeredId);
await anna.keyboard.press('Escape');
await pickWall(anna, layeredId);
await anna.waitForSelector(extRows);
check(
  JSON.stringify(await anna.$$eval(`${extRows} th`, (cells) => cells.map((cell) => cell.textContent))) ===
    JSON.stringify(['Base Constraint', 'Base Offset', 'Base Extension Distance', 'Top Constraint', 'Unconnected Height', 'Top Offset', 'Top Extension Distance']) &&
    (await extField('baseext').inputValue()) === '0 mm' &&
    (await extField('baseext').isDisabled()) &&
    (await extField('topext').inputValue()) === '0 mm' &&
    (await extField('topext').isDisabled()),
  'its Constraints have Base Extension Distance after Base Offset and Top Extension Distance after Top Offset, 0 and greyed: no layer of its type is unlocked',
);
const extSpanBefore = await extSpan(anna);

await anna.click('#pv-side [data-act="stackedittype"]');
await wtTitle('Type Properties');
await anna.click('[data-act="stackwalltpstructure"]');
await wtTitle('Edit Assembly');
const extModify = anna.locator('[data-act="stackwalleamodify"]');
check(await extModify.isDisabled(), 'Edit Assembly: Modify is greyed with no preview');
await anna.click('[data-act="stackwalleapreview"]');
await anna.waitForSelector('#dlg-b .wall-ea-preview svg[data-preview="plan"]');
check(
  (await anna.locator('[data-act="stackwalleapreview"]').textContent()) === 'Preview >>' && (await extModify.isDisabled()),
  '"<< Preview" opens the preview in plan, the button now "Preview >>", and Modify stays greyed',
);
await anna.selectOption('#dlg-b select[data-chg="walleaview"]', 'section');
await anna.waitForSelector('#dlg-b .wall-ea-preview svg[data-preview="section"]');
check(!(await extModify.isDisabled()), 'the section turns Modify on');
await anna.click('[data-act="stackwalleamodify"]');
await anna.waitForSelector('[data-act="stackwalleamodify"][aria-pressed="true"]');
check(
  (await anna.locator('[data-act="stackwalleainsert"]').isDisabled()) && (await anna.locator('.wall-ea-layers tr.on').count()) === 0,
  'Modify is pressed: no row is chosen and Insert is greyed',
);
const extEdge = (row, edge) => `#dlg-b .wall-ea-preview [data-act="stackwalleaedge"][data-a="${row}"][data-edge="${edge}"]`;
// The middle of an edge on the screen: a line has no height, so its box is read, not waited for as seen.
const extEdgeAt = async (row, edge) => {
  const at = await anna.$eval(extEdge(row, edge), (line) => {
    const r = line.getBoundingClientRect();
    return [r.x + r.width / 2, r.y + r.height / 2];
  });
  return { x: at[0], y: at[1] };
};
const extZoom = async (row, edge, notches) => {
  for (let i = 0; i < Math.abs(notches); i += 1) {
    const at = await extEdgeAt(row, edge);
    await anna.mouse.move(at.x, at.y);
    await anna.mouse.wheel(0, notches > 0 ? -100 : 100);
    await anna.waitForTimeout(30);
  }
};
const extPadlock = '#dlg-b .wall-ea-preview [data-act="stackwalleapadlock"]';
const extUnlock = async (row, edge, words) => {
  await extZoom(row, edge, 10);
  const at = await extEdgeAt(row, edge);
  await anna.mouse.click(at.x, at.y);
  await anna.waitForSelector(`${extPadlock}[data-open="false"]`);
  check(
    (await anna.locator(extPadlock).getAttribute('aria-label')) === `Unlock the ${edge} of row ${row + 1}`,
    `zoomed in with the wheel, she picks ${words}'s ${edge} edge: a padlock shows there, closed`,
  );
  await anna.click(extPadlock);
  await anna.waitForSelector(`${extPadlock}[data-open="true"]`);
  pass(`a click opens it: ${words} runs past the wall's ${edge === 'top' ? 'top' : 'base'}`);
  await extZoom(row, edge, -10);
};
await extUnlock(0, 'top', 'the exterior finish');
await extUnlock(4, 'bottom', 'the interior finish');
await anna.click('[data-act="stackwalleaok"]');
await wtTitle('Type Properties');
await anna.click('[data-act="stackwalltpok"]');
await anna.waitForFunction(() => document.querySelector('#dlg').hidden);
await until(
  async () => (await asAnna('wall-types')).types.find((t) => t.id === extTypeId).assembly.layers.map((layer) => layer.extends ?? 'none'),
  (layers) => JSON.stringify(layers) === JSON.stringify(['top', 'none', 'bottom']),
  "OK and OK: the server's type has the exterior finish unlocked at its top and the interior finish at its bottom",
);
await anna.waitForFunction(
  (w) => ['baseext', 'topext'].every((name) => document.querySelector(`#pv-side [data-key="wallcon-${name}:${w}"]`)?.disabled === false),
  layeredId,
);
pass('both distances can be typed now');

const extType = async (name, text) => {
  await extField(name).fill(text);
  await extField(name).press('Tab');
};
const extSpanIs = (page, [low, high]) =>
  page.waitForFunction(([w, lo, hi]) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b && b.min[2] === lo && b.max[2] === hi;
  }, [layeredId, low, high]);
await extType('topext', '400');
for (const page of [anna, ben]) await extSpanIs(page, [extSpanBefore[0], extSpanBefore[1] + 400]);
pass('Top Extension Distance 400: in both browsers the wall is built 400 higher, the exterior finish over its top');
await extType('baseext', '-300');
for (const page of [anna, ben]) await extSpanIs(page, [extSpanBefore[0] - 300, extSpanBefore[1] + 400]);
check(
  (await extField('baseext').inputValue()) === '-300 mm' && (await extField('topext').inputValue()) === '400 mm',
  'Base Extension Distance -300: 300 lower too, the interior finish under its base; the palette reads both',
);

const extKernel = process.env.STACK_GEOMETRY === 'kernel';
// The edits to take back, the last first.
let extSteps = ['wall.levels', 'wall.levels', 'wall.type.layers'];
if (extKernel) {
  // A section across the wall, through its middle, looking along it.
  const extArgs = JSON.parse(extWallAsItWas);
  const extMid = ['start', 'end']
    .map((name) => extArgs.recipe.args[name].map((text) => Number(String(text).split(':').pop()) / 6400))
    .reduce((a, b) => [(a[0] + b[0]) / 2 + extArgs.placement.x, (a[1] + b[1]) / 2 + extArgs.placement.y]);
  await anna.keyboard.press('Escape');
  await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
  await anna.click('#ribbon [data-rb-body="view"] [data-act="dtool"][data-a="architecture:section"]');
  await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
  const extA = await onPlan(anna, extMid[0], extMid[1] - 1500);
  const extB = await onPlan(anna, extMid[0], extMid[1] + 1500);
  const extSectionsBefore = await anna.locator('g.secmark[data-kind="section"]').evaluateAll((marks) => marks.map((m) => m.dataset.section));
  await anna.mouse.click(extA.x, extA.y);
  await anna.mouse.click(extB.x, extB.y);
  await anna.keyboard.press('Escape');
  await anna.waitForFunction(
    (before) => [...document.querySelectorAll('g.secmark[data-kind="section"]')].some((m) => !before.includes(m.dataset.section)),
    extSectionsBefore,
  );
  const extSection = await anna.evaluate(
    (before) => [...document.querySelectorAll('g.secmark[data-kind="section"]')].find((m) => !before.includes(m.dataset.section)).dataset.section,
    extSectionsBefore,
  );
  const extHead = await boxOf(anna.locator(`g.secmark[data-section="${extSection}"] [data-section-head]`), "the section's head");
  await anna.mouse.dblclick(extHead.x + extHead.width / 2, extHead.y + extHead.height / 2);
  await anna.waitForFunction((view) => S.view === `sec-${view}`, extSection);
  const extLines = `#pv-canvas g.drawn[data-section-view] [data-element="${layeredId}"]`;
  await anna.waitForSelector(extLines);
  const extOn = await anna.locator(extLines).first().evaluate((line) => {
    const r = line.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  });
  await anna.mouse.click(extOn.x, extOn.y);
  const extSheet = `#pv-canvas [data-wall-sheet="${layeredId}"]`;
  await anna.waitForSelector(`${extSheet} [data-wall-shape="ltop"]`);
  const extArrowAt = (which) =>
    anna.$eval(`${extSheet} [data-wall-shape="${which}"]`, (a) => {
      const r = a.getBoundingClientRect();
      return [r.x + r.width / 2, r.y + r.height / 2];
    });
  const [ltop, lbase, top, base] = await Promise.all(['ltop', 'lbase', 'top', 'base'].map(extArrowAt));
  check(
    ltop[1] < top[1] && lbase[1] > base[1] && ltop[0] !== lbase[0],
    'in a section across the wall, an arrow stands over the exterior finish above its top and one under the interior finish below its base',
  );
  const extPerPixel = await anna.evaluate(() => 1 / document.querySelector('#pv-canvas svg').getScreenCTM().a);
  await anna.mouse.move(ltop[0], ltop[1]);
  await anna.mouse.down();
  for (let i = 1; i <= 10; i += 1) {
    await anna.mouse.move(ltop[0], ltop[1] - (200 / extPerPixel) * (i / 10));
    await anna.waitForTimeout(16);
  }
  await anna.mouse.up();
  await anna.waitForFunction(
    (w) => window.spare.pending.length === 0 && window.spare.elements.get(w)?.el.recipe.args.extension?.top !== `length:q0:${400 * 6400}`,
    layeredId,
  );
  const extDragged = await anna.evaluate((w) => Number(String(window.spare.elements.get(w).el.recipe.args.extension.top).split(':').pop()) / 6400, layeredId);
  check(Math.abs(extDragged - 600) < 3, `dragged up about 200, the arrow makes the Top Extension Distance ${extDragged}`);
  // Back in the plan; the section's own step is taken back with the rest, so it goes too.
  await anna.click('button.leaf[data-act="view"][data-a="l1"]');
  await anna.waitForFunction(() => S.view === 'l1');
  extSteps = ['wall.levels', 'view.create', ...extSteps];
  for (const cmd of extSteps) await undoOnce(anna, cmd);
  for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${extSection}"]`, { state: 'detached' });
} else {
  pass("(the stand-in draws no sections: the kernel run drags the layers' arrows)");
  await anna.keyboard.press('Escape');
  for (const cmd of extSteps) await undoOnce(anna, cmd);
}
for (const page of [anna, ben]) await asBefore(page, layeredId, extWallAsItWas);
await until(
  async () => JSON.stringify((await asAnna('wall-types')).types.find((t) => t.id === extTypeId)),
  (text) => text === extTypeAsItWas,
  'the undos take its type back',
);
pass(`${extSteps.length} undos leave the wall and its type as they were, in both browsers`);
