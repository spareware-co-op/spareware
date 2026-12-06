console.log('\n   Site with a breakline: imported with its survey, taken away and back, drawn with the tool');
// Covers: app/tools/architecture/site.js app/connect.css crates/construct-site/src/breaks.rs
//   crates/construct-site/src/surface.rs crates/construct-site/src/tile.rs
//   crates/construct-site/src/site.rs crates/construct-survey/src/place.rs
//   crates/construct-api/src/cloud/survey.rs crates/construct-api/src/cloud/site.rs
//   crates/construct-regen/src/sites.rs server/src/survey.rs
// Anna picks a LandXML survey in the Site tool: a kite of four points in the cell of her plan's
// middle, A and C 12 m apart across it, B and D 4 m apart, with a breakline from A to C, in the
// survey point's coordinates in millimetres. The dialog says one breakline segment is placed;
// Make site sends the site and then the breakline, two parts. The server fills the tile with the
// breakline (its ground's triangles now follow it), and both pages draw it dashed. Picked, her
// palette lists the cell's one breakline; deleted there, both pages lose it, and her undo brings
// it back. Deleted again, she draws it with the Breakline tool, a click on A and on C and Enter,
// and both pages draw it again from the server's fill. A breakline from B to D crosses it: the
// server's words say so beside the tool, and nothing changes. The site is deleted so every plan
// ends as it began.
const kbCell = 50000;
const [kbCx, kbCy] = [Math.floor(stX / kbCell) * kbCell, Math.floor(stY / kbCell) * kbCell];
const kbX0 = Math.min(Math.max(stX - 6000, kbCx + 1000), kbCx + 37000);
const kbY0 = Math.min(Math.max(stY, kbCy + 3000), kbCy + 47000);
const [kbA, kbB, kbC, kbD] = [[kbX0, kbY0], [kbX0 + 6000, kbY0 - 2000], [kbX0 + 12000, kbY0], [kbX0 + 6000, kbY0 + 2000]];
const kbLand = ([x, y]) => `${suvNorth + y - suvAtY} ${suvEast + x - suvAtX} 0`;
const kbXml = `<LandXML><Units><Metric linearUnit="millimeter"/></Units><Surfaces><Surface name="Kerb">
<SourceData><Breaklines><Breakline><PntList3D>${kbLand(kbA)} ${kbLand(kbC)}</PntList3D></Breakline></Breaklines></SourceData>
<Definition><Pnts>${[kbA, kbB, kbC, kbD].map((p) => `<P>${kbLand(p)}</P>`).join('')}</Pnts></Definition>
</Surface></Surfaces></LandXML>`;
const kbSteps = ([x, y]) => [x * 6400, y * 6400, 0];
await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:site"]');
await anna.waitForSelector(stField('site-tool-name'));
await stType('site-tool-name', 'Kerbed');
await stType('site-tool-longest', '');
await anna.locator('#pv-side input[data-key="site-file"]').setInputFiles({ name: 'kerb.xml', mimeType: 'application/xml', buffer: Buffer.from(kbXml) });
await anna.waitForFunction(() => window.spare.siteImport.reading?.placed?.points.length === 4 && !window.spare.siteImport.asking);
check((await anna.locator('#dlg [data-import-breaks]').getAttribute('data-import-breaks')) === '1', 'the dialog says the one breakline segment is placed with the points');
await anna.click('#dlg-f [data-act="stacksiteimportmake"]');
await anna.waitForSelector('#pv-side [data-site-import-sent="2"][data-site-import-parts="2"]');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.breaklines');
const kbHeld = () => [...window.spare.sites.entries()].find(([, held]) => held.record.name === 'Kerbed')?.[0];
for (const page of [anna, ben]) await page.waitForFunction(kbHeld);
const kbId = await anna.evaluate(kbHeld);
const kbTile = `${kbId}.t.${kbCx / kbCell}_${kbCy / kbCell}`;
const kbAlong = JSON.stringify([kbSteps(kbA), kbSteps(kbC)].map(([x, y]) => [x, y]));
const kbFilled = (want) => until(() => asAnna(`filled/${kbTile}`), (got) => JSON.stringify(got.recipe?.args?.breaks ?? []) === want, `the server fills the tile with ${want === '[]' ? 'no breakline' : 'the breakline from A to C'}`);
await kbFilled(`[${kbAlong}]`);
// Attached, not visible: a level breakline is a path with no height, which never counts as visible.
const kbDrawn = (page) => page.waitForSelector(`${stGroup(kbTile)} path.site-break[data-site-breaks="1"]`, { state: 'attached' });
const kbGone = (page) => page.waitForFunction((selector) => document.querySelector(selector) !== null && document.querySelector(`${selector} path.site-break`) === null, stGroup(kbTile));
for (const page of [anna, ben]) await kbDrawn(page);
pass('Make site sends the site and then its breakline: the server fills the tile with it, and both pages draw it');
await shot(ben, 'ben-site-breakline');

await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await clickModel(anna, kbX0 + 6000, kbY0 + 500);
await anna.waitForSelector('#pv-side [data-site-breaks="1"]');
// The palette holds the cell's breakline segments, a list of [start, end] each.
const kbListed = await anna.evaluate(() => JSON.stringify(window.spare.sitePanel.breaks));
check(kbListed === JSON.stringify([[kbSteps(kbA), kbSteps(kbC)]]), `picked, her palette lists the cell's one breakline, from A to C: ${kbListed}`);
await anna.click('#pv-side [data-act="stacksitebreakdelete"][data-a="0"]');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.breaklines.delete');
await kbFilled('[]');
for (const page of [anna, ben]) await kbGone(page);
pass('deleted in her palette, the breakline is gone from both pages');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await kbFilled(`[${kbAlong}]`);
for (const page of [anna, ben]) await kbDrawn(page);
pass('her undo brings the breakline back, in both pages');
await anna.waitForSelector('#pv-side [data-act="stacksitebreakdelete"][data-a="0"]');
await anna.click('#pv-side [data-act="stacksitebreakdelete"][data-a="0"]');
await kbFilled('[]');
for (const page of [anna, ben]) await kbGone(page);

// The tile picked, the ribbon shows its own tab: she opens the Site tab for the Breakline tool.
await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:sitebreak"]');
await anna.waitForSelector('#pv-side [data-site-break-tool]');
const kbPick = async (at, count) => {
  await clickModel(anna, ...at);
  await anna.waitForFunction((n) => window.spare.siteBreak.corners.length === n, count);
};
await kbPick(kbA, 1);
await kbPick(kbC, 2);
check(
  await anna.evaluate((want) => JSON.stringify(window.spare.siteBreak.corners) === want, kbAlong),
  'each click picks the nearest point of the site: A, then C',
);
await anna.keyboard.press('Enter');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.breaklines' && window.spare.siteBreak.corners.length === 0);
await kbFilled(`[${kbAlong}]`);
for (const page of [anna, ben]) await kbDrawn(page);
pass('drawn with the Breakline tool, a click on A and on C and Enter, the breakline is back in both pages');
await kbPick(kbB, 1);
await kbPick(kbD, 2);
await anna.keyboard.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="site-break"]');
const kbWords = await anna.locator('#pv-side [data-problem="site-break"]').textContent();
check(kbWords.includes('crosses the breakline') && kbWords.includes('breaklines meet only at their corners'), `a breakline from B to D crosses it, in the server's words beside the tool: "${kbWords}"`);
await kbFilled(`[${kbAlong}]`);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.siteBreak.corners.length === 0);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the kerbed tile's included, matches the server's`);
}
await anna.evaluate((id) => window.spare.edit('site.delete', { element: id }), kbId);
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.sites.has(id), kbId);
await anna.keyboard.press('Escape');

