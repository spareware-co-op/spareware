console.log('\n   Site with a pad: a sub-division given an elevation, built flat, its cut and fill shown');
// Covers: app/tools/architecture/site.js app/connect.css crates/construct-site/src/subdivision.rs
//   crates/construct-site/src/volume.rs crates/construct-site/src/site.rs
//   crates/construct-api/src/cloud/site.rs crates/construct-regen/src/site_plan.rs
//   crates/construct-regen/src/sites.rs server/src/service.rs
// Anna picks the lawn's tile and types an elevation for the lawn in her palette, 1.5 m: above the
// site's ground there (its middle is 1 m up), so the lawn is a pad that only fills. The server
// fills the tile with the pad's elevation, both pages draw its ground as a pad, and her palette
// shows its cut and fill over the whole site as the server works them out: no cut, some fill.
// Every body both pages build, the pad's flat one included, matches the server's below. Her undo
// makes the lawn plain ground again, in both pages.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await clickModel(anna, sdX0 + 3000, sdY0 + 3000);
await anna.waitForSelector('#pv-side [data-site-subs="1"]');
const sdLevel = 1500 * 6400;
await stType('site-sub:0:elevation', '1500 mm');
await until(
  () => asAnna(`filled/${sdTile}`),
  (got) => got.recipe?.args?.grounds?.[0]?.elevation === sdLevel,
  'the server fills the tile with the lawn as a pad 1.5 m up',
);
for (const page of [anna, ben]) {
  await page.waitForSelector(`${stGroup(sdTile)} path.site-ground[data-ground="${sdId}"][data-pad="${sdLevel}"]`);
}
pass('the lawn given an elevation in her palette is a pad: the server fills its tile with it, and both pages draw it as one');
const sdPad = await until(
  () => asAnna(`filled/${sdId}`),
  (got) => got.pad !== undefined,
  "the server gives the pad's cut and fill",
);
check(
  sdPad.pad.cut_m3 === '0.000' && Number(sdPad.pad.fill_m3) > 0,
  `a pad above the ground only fills: cut ${sdPad.pad.cut_m3} m³, fill ${sdPad.pad.fill_m3} m³`,
);
await anna.waitForFunction(
  (want) => document.querySelector(`#pv-side [data-site-pad="${want.id}"]`)?.textContent === want.words,
  { id: sdId, words: `Cut ${sdPad.pad.cut_m3} m³, fill ${sdPad.pad.fill_m3} m³` },
);
pass('her palette shows the pad’s cut and fill over the whole site as the server works them out');
await shot(ben, 'ben-site-pad');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await sdFilled(sdGround('concrete-regular'));
for (const page of [anna, ben]) {
  await page.waitForFunction((selector) => document.querySelector(selector) === null, `${stGroup(sdTile)} path.site-ground[data-pad]`);
  await sdDrawn(page, 'concrete-regular');
}
pass('her undo makes the lawn plain ground again, in both pages');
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

