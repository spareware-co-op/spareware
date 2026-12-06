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
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:detail-region"]').click();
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

