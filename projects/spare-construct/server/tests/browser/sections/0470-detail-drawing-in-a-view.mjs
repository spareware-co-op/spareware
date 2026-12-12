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
  await page.locator(`#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:${tool}"]`).click();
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
// Each corner clicked zoomed in about it (the curtain walls section's helper): at the plan's zoom the
// wall the openings section left along y 9000 is within the snaps' reach of the corners and its
// faces took them. Zoomed in, the first two land on that wall's end and middle (7000, 9000 and
// 9000, 9000 exactly) and the others a step of the increments from the one before; then zoom to fit.
for (const corner of [[7000, 9000], [9000, 9000], [9000, 10000], [7000, 10000]]) await cwClickZoomed(corner);
await anna.waitForSelector('#pv-side [data-detail-corners]:has-text("4 picked")');
await anna.keyboard.press('Enter');
// Zoom to fit only now: the button keeps the keyboard once clicked, and an Enter before this would
// press it in place of making the region.
await anna.click('.rb-nav [data-act="zoom"][data-a="fit"]');
await anna.evaluate(() => document.activeElement?.blur());
await anna.waitForTimeout(300);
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
