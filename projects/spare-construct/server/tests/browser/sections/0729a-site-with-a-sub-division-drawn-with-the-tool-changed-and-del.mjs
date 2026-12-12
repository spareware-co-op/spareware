console.log('\n   Site with a sub-division: drawn with the tool, changed and deleted in the palette, an overlap refused');
// Covers: app/tools/architecture/site.js app/connect.css crates/construct-site/src/subdivision.rs
//   crates/construct-site/src/refine.rs crates/construct-site/src/snap.rs
//   crates/construct-site/src/tile.rs crates/construct-site/src/site.rs
//   crates/construct-api/src/cloud/site.rs crates/construct-regen/src/sites.rs
//   crates/construct-regen/src/site_plan.rs crates/construct-regen/src/kernel/site.rs
// Anna makes a site over the cell of her plan's middle (a 48 m square, 1 m in from the cell's
// sides, its middle 1 m up). With the Sub-division tool she types a name, Lawn, and a material,
// clicks the four corners of a 6 m square near the plan's middle, and Enter keeps it: the server
// fills the tile with that ground (`grounds`: the lawn's ID and the material typed), and both
// pages draw it shaded. Picked by its ground, her palette lists the lawn by its name; its material
// changed there, both pages draw it in the new one, and her undo puts the old one back. Deleted in
// her palette, both pages lose it, and her undo brings it back. A second outline across the lawn
// is refused in the server's words beside the tool, naming the lawn, and nothing changes. The site
// is deleted so every plan ends as it began, its sub-division with it.
const sdCell = 50000;
const [sdCx, sdCy] = [Math.floor(stX / sdCell) * sdCell, Math.floor(stY / sdCell) * sdCell];
const sdX0 = Math.min(Math.max(stX - 3000, sdCx + 4000), sdCx + 40000);
const sdY0 = Math.min(Math.max(stY - 3000, sdCy + 4000), sdCy + 40000);
const sdSquare = [[sdX0, sdY0], [sdX0 + 6000, sdY0], [sdX0 + 6000, sdY0 + 6000], [sdX0, sdY0 + 6000]];
// Across the lawn sideways, within its own rows, so every corner is in the plan's view: a corner
// 3 m past the lawn both ways is off the bottom of a plan whose middle is near the cell's corner.
const sdAcross = [[sdX0 + 3000, sdY0 + 2000], [sdX0 + 9000, sdY0 + 2000], [sdX0 + 9000, sdY0 + 4000], [sdX0 + 3000, sdY0 + 4000]];
const sdSite = 'S-SUBS';
const sdTile = `${sdSite}.t.${sdCx / sdCell}_${sdCy / sdCell}`;
const sdPoint = (x, y, z) => ({ x: `${x} mm`, y: `${y} mm`, elevation: `${z} mm` });
const sdPoints = [
  sdPoint(sdCx + 1000, sdCy + 1000, 0),
  sdPoint(sdCx + 49000, sdCy + 1000, 0),
  sdPoint(sdCx + 49000, sdCy + 49000, 0),
  sdPoint(sdCx + 1000, sdCy + 49000, 0),
  sdPoint(sdCx + 25000, sdCy + 25000, 1000),
];
await anna.evaluate((args) => window.spare.edit('site.create', args), { element: sdSite, name: 'Lawned', points: sdPoints });
for (const page of [anna, ben]) await page.waitForSelector(`${stGroup(sdTile)} .site-outline`);
const sdClicks = async (corners) => {
  for (const [k, at] of corners.entries()) {
    await clickModel(anna, ...at);
    await anna.waitForFunction((n) => window.spare.siteSub.corners.length === n, k + 1);
  }
};
await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:sitesub"]');
await anna.waitForSelector('#pv-side [data-site-sub-tool]');
await stType('site-sub-name', 'Lawn');
await stType('site-sub-material', 'concrete-regular');
await sdClicks(sdSquare);
check(
  await anna.evaluate((want) => JSON.stringify(window.spare.siteSub.corners) === want, JSON.stringify(sdSquare)),
  'each click is a corner of the lawn, where it was clicked',
);
await anna.keyboard.press('Enter');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.subdivision' && window.spare.siteSub.corners.length === 0);
const sdHeld = () => [...window.spare.siteSubs.entries()].find(([, held]) => held.record.name === 'Lawn')?.[0];
for (const page of [anna, ben]) await page.waitForFunction(sdHeld);
const sdId = await anna.evaluate(sdHeld);
const sdGround = (material) => JSON.stringify([{ id: sdId, material }]);
const sdFilled = (want) =>
  until(() => asAnna(`filled/${sdTile}`), (got) => JSON.stringify(got.recipe?.args?.grounds ?? []) === want, `the server fills the tile with ${want === '[]' ? 'no sub-division' : want}`);
const sdDrawn = (page, material) => page.waitForSelector(`${stGroup(sdTile)} path.site-ground[data-ground="${sdId}"][data-material="${material}"]`);
const sdGone = (page) =>
  page.waitForFunction((selector) => document.querySelector(selector) !== null && document.querySelector(`${selector} path.site-ground`) === null, stGroup(sdTile));
await sdFilled(sdGround('concrete-regular'));
for (const page of [anna, ben]) await sdDrawn(page, 'concrete-regular');
pass('the Sub-division tool keeps the lawn: the server fills the tile with its ground, and both pages draw it shaded');
await shot(ben, 'ben-site-subdivision');

await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await clickModel(anna, sdX0 + 3000, sdY0 + 3000);
await anna.waitForSelector('#pv-side [data-site-subs="1"]');
check((await anna.locator(stField('site-sub:0:name')).inputValue()) === 'Lawn', 'picked by its ground, her palette lists the lawn by its name');
await stType('site-sub:0:material', 'earth-average');
await sdFilled(sdGround('earth-average'));
for (const page of [anna, ben]) await sdDrawn(page, 'earth-average');
pass('its material changed in her palette, both pages draw the lawn in the new one');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await sdFilled(sdGround('concrete-regular'));
for (const page of [anna, ben]) await sdDrawn(page, 'concrete-regular');
pass('her undo puts the old material back, in both pages');
await anna.waitForSelector(`#pv-side [data-act="stacksitesubdelete"][data-a="${sdId}"]`);
await anna.click(`#pv-side [data-act="stacksitesubdelete"][data-a="${sdId}"]`);
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.subdivision.delete');
await sdFilled('[]');
for (const page of [anna, ben]) await sdGone(page);
pass('deleted in her palette, the lawn is gone from both pages');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await sdFilled(sdGround('concrete-regular'));
for (const page of [anna, ben]) await sdDrawn(page, 'concrete-regular');
pass('her undo brings the lawn back, in both pages');

// The tile picked, the ribbon shows its own tab: she opens the Site tab for the Sub-division tool.
await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:sitesub"]');
await anna.waitForSelector('#pv-side [data-site-sub-tool]');
await sdClicks(sdAcross);
await anna.keyboard.press('Enter');
await anna.waitForSelector('#pv-side [data-problem="site-sub"]');
const sdWords = await anna.locator('#pv-side [data-problem="site-sub"]').textContent();
check(
  sdWords.includes('it overlaps Lawn') && sdWords.includes('may share sides but no ground'),
  `a second outline across the lawn is refused in the server's words beside the tool: "${sdWords}"`,
);
await sdFilled(sdGround('concrete-regular'));
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => window.spare.siteSub.corners.length === 0);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the lawned tile's included, matches the server's`);
}
await anna.evaluate((id) => window.spare.edit('site.delete', { element: id }), sdSite);
for (const page of [anna, ben]) {
  await page.waitForFunction(([site, sub]) => !window.spare.sites.has(site) && !window.spare.siteSubs.has(sub), [sdSite, sdId]);
}
await anna.keyboard.press('Escape');

