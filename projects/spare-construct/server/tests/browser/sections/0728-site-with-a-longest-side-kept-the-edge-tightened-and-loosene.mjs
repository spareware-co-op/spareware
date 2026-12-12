console.log('\n   Site with a longest side kept: the edge tightened and loosened, a tile with a hole');
// Covers: app/tools/architecture/site.js crates/construct-site/src/tile.rs
//   crates/construct-site/src/surface.rs crates/construct-site/src/site.rs
//   crates/construct-api/src/cloud/survey.rs crates/construct-api/src/cloud/site.rs
//   crates/construct-regen/src/site_plan.rs crates/construct-regen/src/kernel/site.rs
//   server/src/survey.rs
// Anna picks a survey file in the Site tool: points a metre apart over a 20 m square in the cell
// of her plan's middle, with none in a 5 m square at its middle, in the survey point's
// coordinates. With a longest side kept of 50 m typed in the dialog, the server's edge is the
// square's 80 sides; tightened to 2 m, the gap in the middle is no ground, so the edge has more
// sides, drawn over the points. Make site sends the longest side with the points: the site's
// record holds it, the server fills the tile with two rings (the square, the hole) and no outline,
// and both pages draw the tile's ground with the hole left out. Picked, her palette shows 2000 mm;
// cleared there, the tile is one ring again in both pages, and her undo brings the hole back. The
// site is deleted so every plan ends as it began.
const lgsCell = 50000;
const [lgsCx, lgsCy] = [Math.floor(stX / lgsCell) * lgsCell, Math.floor(stY / lgsCell) * lgsCell];
const lgsStart = (at, cell) => Math.min(Math.max(at - 10000, cell + 1000), cell + 29000);
const [lgsX0, lgsY0] = [lgsStart(stX, lgsCx), lgsStart(stY, lgsCy)];
let lgsCsv = 'North,East,Elevation\n';
for (let a = 0; a <= 20; a += 1) {
  for (let b = 0; b <= 20; b += 1) {
    if (a >= 8 && a <= 12 && b >= 8 && b <= 12) continue;
    const [x, y] = [lgsX0 + a * 1000, lgsY0 + b * 1000];
    lgsCsv += `${suvNorth + y - suvAtY},${suvEast + x - suvAtX},${a * 40 + b * 20}\n`;
  }
}
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:site"]');
await anna.waitForSelector(stField('site-tool-name'));
await stType('site-tool-name', 'Holed');
await anna.locator('#pv-side input[data-key="site-file"]').setInputFiles({ name: 'holed.csv', mimeType: 'text/csv', buffer: Buffer.from(lgsCsv) });
await anna.waitForSelector('#dlg [data-import-peek]');
for (const [key, column] of [['east', '2'], ['north', '1'], ['elevation', '3']]) await anna.selectOption(`#dlg select[data-key="import:${key}"]`, column);
await anna.selectOption('#dlg select[data-key="import:unit"]', 'mm');
await anna.waitForFunction(() => window.spare.siteImport.reading?.placed?.points.length === 416 && !window.spare.siteImport.asking);
const lgsEdge = async (typed) => {
  await anna.locator('#dlg input[data-key="import-longest"]').fill(typed);
  await anna.locator('#dlg input[data-key="import-longest"]').press('Enter');
  await anna.waitForFunction((t) => window.spare.siteTool.longest === t && !window.spare.siteImport.asking && window.spare.siteImport.reading?.edge, typed);
  return Number(await anna.locator('#dlg [data-import-edge]').getAttribute('data-import-edge'));
};
const lgsLoose = await lgsEdge('50 m');
check(lgsLoose === 80, `with every triangle kept (50 m), the server's edge is the square's 80 sides: ${lgsLoose}`);
const lgsTight = await lgsEdge('2 m');
check(lgsTight > 80, `tightened to 2 m, the gap in the middle is no ground: the edge has ${lgsTight} sides`);
check(await anna.evaluate(() => window.spare.siteImport.reading.edge.sides.length === window.spare.siteImport.reading.edge.count), 'every side of the edge is sent to draw over the points');
await anna.click('#dlg-f [data-act="stacksiteimportmake"]');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.create');
const lgsHeld = () => [...window.spare.sites.entries()].find(([, held]) => held.record.name === 'Holed')?.[0];
for (const page of [anna, ben]) await page.waitForFunction(lgsHeld);
const lgsId = await anna.evaluate(lgsHeld);
check((await anna.evaluate((id) => window.spare.sites.get(id).record.recipe.args.longest, lgsId)) === 'length:q0:12800000', "Make site sends the longest side kept: the site's record holds 2 m");
const lgsTile = `${lgsId}.t.${lgsCx / lgsCell}_${lgsCy / lgsCell}`;
await until(() => stServerTiles(lgsId), (got) => got.length === 1 && got[0] === lgsTile, 'the server keeps the holed site as one tile');
const lgsRings = await until(() => asAnna(`filled/${lgsTile}`), (got) => got.recipe?.args?.rings !== undefined, 'the server fills the tile with its rings');
check(lgsRings.recipe.args.rings.length === 2 && lgsRings.recipe.args.outline === undefined, 'the server fills the tile with two rings, the square and the hole, and no outline');
const lgsFill = await stFilled(lgsTile);
const lgsHoled = (page) => page.waitForSelector(`${stGroup(lgsTile)} path.site-hit[fill-rule="evenodd"]`);
const lgsWhole = (page) => page.waitForSelector(`${stGroup(lgsTile)} polygon.site-hit`);
for (const page of [anna, ben]) {
  await stAgrees(page, lgsTile, lgsFill);
  await lgsHoled(page);
}
pass("both pages draw the tile's ground with the hole left out, its edge and the server's contours");
await shot(ben, 'ben-site-holed');

// Picked by its ground beside her plan's middle, away from the hole: the palette shows 2000 mm.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
const lgsPick = (at, start) => {
  const near = Math.min(Math.max(at, start + 500), start + 19500);
  return near > start + 6500 && near < start + 13500 ? start + 3000 : near;
};
await clickModel(anna, lgsPick(stX, lgsX0), lgsPick(stY, lgsY0));
await anna.waitForSelector(stField('site-longest'));
check((await anna.locator(stField('site-longest')).inputValue()) === '2000 mm', "Anna picks the site: her palette shows its longest side kept, 2000 mm");
await stType('site-longest', '');
for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.sites.get(id)?.record.recipe.args.longest === undefined, lgsId);
for (const page of [anna, ben]) await lgsWhole(page);
pass('cleared in her palette, every side is kept: the tile is one ring again in both pages');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.set');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await lgsHoled(page);
pass('her undo brings the longest side and the hole back, in both pages');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the holed tile's included, matches the server's`);
}
await anna.evaluate((id) => window.spare.edit('site.delete', { element: id }), lgsId);
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.sites.has(id), lgsId);
await anna.keyboard.press('Escape');

