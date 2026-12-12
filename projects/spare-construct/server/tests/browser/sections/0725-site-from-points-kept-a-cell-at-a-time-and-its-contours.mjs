console.log('\n   Site from points, kept a cell at a time, and its contours');
// Covers: app/tools/architecture/site.js app/tools/architecture/site-cells.js crates/construct-site/
//   crates/construct-api/src/cloud/site.rs crates/construct-regen/src/sites.rs
//   crates/construct-regen/src/site_plan.rs crates/construct-regen/src/kernel/site.rs
//   crates/construct-regen/src/parameters.rs crates/construct-regen/src/regenerator.rs
//   app/core/registry.js app/core/state.js app/core/shapes.js app/core/channel.js app/core/parameters.js
// Anna makes a level of her own (60 m up, so its plan is clear ground whatever the sections before
// drew) and its plan; Ben stays on the plan he has, another level's. With the Site tool Anna clicks
// four corners of a 6 m square at elevation 0 and its middle at 3 m, and Enter makes the site: its
// one tile, the cell it stands in, is drawn in both pages with its edge and its contours, each at
// the elevation the server filled it with, the major ones marked, on her plan and on his, as a site
// stands on no level. Her undo takes it away in both pages and her redo puts it back. She picks it
// by its ground: her palette shows the server's count of the tile's triangles and the cell's five
// points. A halved contour interval (site.set) gives both pages the server's new contours; the
// middle point's new elevation (site.point, from where it stands) and a point added and taken off
// again (site.point.delete) are seen in both, though the tile's own record is as it was. A point
// 3 km off makes the server keep the site in many cells, and each page loads only the tiles in its
// view. A thickness of zero is refused, in the server's words beside the fields; a new name is
// kept. Delete site takes every tile away in both pages and her undo puts them back; a fresh load
// draws the same contours; and the site is deleted so every plan ends as it began. Ben only
// watches, so no claim of his is in her way.
const stLevel = { level: 'ST-L', name: 'Site check', elevation: '60000 mm' };
const stPlan = 'VP-st';
const stLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const stHeld = () => [...window.spare.sites.entries()].find(([, held]) => held.record.name === 'Ground')?.[0];
const stTilesOf = (page, site) =>
  page.evaluate((id) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'site.tile' && p.el.recipe.args.site === id).map((p) => p.el.id).sort(), site);
const stGroup = (id) => `#pv-canvas g.element[data-id="${id}"]`;
const stField = (key) => `#pv-side input[data-key="${key}"]`;
// The contours the server filled a tile with: their elevations in its order, the major ones, and
// how many triangles its ground has.
const stFilled = async (id) => {
  const filled = await asAnna(`filled/${id}`);
  const contours = filled.recipe?.args?.contours ?? [];
  return {
    all: contours.map((c) => c.elevation),
    major: contours.filter((c) => c.major).map((c) => c.elevation),
    faces: filled.recipe?.args?.faces?.length,
  };
};
// Waits until a page draws the tile's edge, and exactly the contours the server filled it with.
const stAgrees = (page, id, want) =>
  page.waitForFunction(
    ([selector, all, major]) => {
      const lines = [...document.querySelectorAll(`${selector} .site-contour`)];
      return (
        document.querySelector(`${selector} .site-outline`) !== null &&
        lines.map((l) => l.dataset.elevation).join() === all.join() &&
        lines.filter((l) => l.classList.contains('major')).map((l) => l.dataset.elevation).join() === major.join()
      );
    },
    [stGroup(id), want.all, want.major],
  );
// The server's tiles of the site, by their kind.
const stServerTiles = async (site) => Object.keys((await asAnna('kind/site.tile')).pieces).filter((id) => id.startsWith(`${site}.t.`));
// The row of the selected tile's cell that holds the point at x, y (millimetres), once the palette lists it.
const stRow = (x, y) =>
  anna.waitForFunction(
    ([px, py]) => {
      const points = window.spare.sitePanel.points;
      const k = points?.findIndex(([a, b]) => a === px * 6400 && b === py * 6400) ?? -1;
      return k >= 0 && document.querySelector(`#pv-side input[data-key="site-point:${k}:elevation"]`) ? k : false;
    },
    [x, y],
  ).then((handle) => handle.jsonValue());
const stType = async (key, value) => {
  await anna.locator(stField(key)).fill(value);
  await anna.locator(stField(key)).press('Enter');
};

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), stLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === stLevel.level), 'the site check level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Site check plan', level }),
  [stPlan, stLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === stPlan), "the site check level's plan is made");
await anna.click(stLeaf('Site check plan'));
await anna.waitForFunction((view) => window.spare.openView === view, stPlan);
check(await ben.evaluate((view) => window.spare.openView !== view && S.screen === 'plan', stPlan), "Ben's page shows a plan of another level");

// The middle of Anna's plan on screen, to the nearest metre: the site's 6 m square is round it.
const [stX, stY] = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const frame = document.querySelector('#pv-canvas').getBoundingClientRect();
  const point = svg.createSVGPoint();
  point.x = frame.left + frame.width / 2;
  point.y = frame.top + frame.height / 2;
  const at = point.matrixTransform(svg.getScreenCTM().inverse());
  return [Math.round(at.x / 1000) * 1000, Math.round(at.y / 1000) * 1000];
});
const stCorners = [[stX - 3000, stY - 3000], [stX + 3000, stY - 3000], [stX + 3000, stY + 3000], [stX - 3000, stY + 3000]];

await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:site"]');
await anna.waitForSelector(stField('site-tool-elevation'));
await stType('site-tool-name', 'Ground');
await stType('site-tool-major', '2');
await stType('site-tool-elevation', '0');
for (const [x, y] of stCorners) await clickModel(anna, x, y);
await stType('site-tool-elevation', '3 m');
await clickModel(anna, stX, stY);
await anna.waitForFunction(() => window.spare.siteTool.picks.length === 5);
// Each click is drawn on the next frame, so the points are waited for, not counted at once.
await until(() => anna.locator('#pv-canvas circle.site-sketch').count(), (n) => n === 5, "Anna's five clicks are drawn as points before the site is made");
pass("Anna's five clicks are drawn as points before the site is made");
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Enter');
const stMade = await ben.waitForFunction(stHeld, null, { timeout: 30000 }).then(() => true, () => false);
if (!stMade) {
  // What Anna's page and the server hold, so a red run says where the site stopped.
  const seen = await anna.evaluate(() => ({
    tool: S.tool,
    picks: window.spare.siteTool.picks.length,
    pending: window.spare.pending.length,
    problems: [...window.spare.problems.entries()],
    focus: document.activeElement?.tagName,
  }));
  const sites = await asAnna('kind/site');
  const named = await Promise.all(
    Object.entries(sites.pieces ?? {}).map(async ([id, hash]) => [id, (await asAnna(`record/${hash}`))?.name]),
  );
  const holding = (page) =>
    page.evaluate(() => ({ head: window.spare.head, sites: [...window.spare.sites.entries()].map(([id, h]) => [id, h.record?.name]) }));
  check(
    false,
    `Enter makes the site (Anna's page: ${JSON.stringify(seen)}, holding ${JSON.stringify(await holding(anna))}; Ben's page holding ${JSON.stringify(await holding(ben))}; the server's sites by name: ${JSON.stringify(named)})`,
  );
}
const stId = await ben.evaluate(stHeld);
const [stTile] = await until(() => stServerTiles(stId), (got) => got.length === 1, 'the server keeps the site as one tile');
const stFirst = await until(() => stFilled(stTile), (got) => got.all.length > 0, 'the server fills the tile with its contours');
check(stFirst.major.length > 0, `the server fills the tile with ${stFirst.all.length} contours, ${stFirst.major.length} of them major`);
await stAgrees(anna, stTile, stFirst);
await stAgrees(ben, stTile, stFirst);
pass("Enter makes the site: both pages draw its one tile's edge and the server's contours, Ben's on another level's plan");
await shot(ben, 'ben-site');

// Her undo takes the site away in both pages, and her redo puts it back.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.create');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id), stTile);
pass("Anna's undo takes the site away, in both pages");
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await stAgrees(anna, stTile, stFirst);
await stAgrees(ben, stTile, stFirst);
pass('her redo puts it back, with the same contours, in both pages');

// She leaves the tool and picks the site by its ground, between the middle and a corner.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await clickModel(anna, stX + 1200, stY + 2400);
await anna.waitForSelector(stField('site-thickness'));
check(
  Number(await anna.locator('#pv-side [data-site-triangles]').textContent()) === stFirst.faces,
  `a click on its ground picks the site: Anna's palette shows the server's ${stFirst.faces} triangles of its tile`,
);
await anna.waitForFunction(() => window.spare.sitePanel.points?.length === 5);
pass("her palette lists the five points of the tile's cell");

// A halved interval: both pages draw the server's new contours.
await stType('site-interval', '500 mm');
const stHalf = await until(() => stFilled(stTile), (got) => got.all.length > stFirst.all.length, 'the server fills the tile with the halved interval');
await stAgrees(anna, stTile, stHalf);
await stAgrees(ben, stTile, stHalf);
pass(`Anna halves the contour interval: both pages draw the server's ${stHalf.all.length} contours`);

// The middle point lowered to 2 m: the tile's record is as it was, and both pages draw the
// server's contours.
const stMiddle = await stRow(stX, stY);
await stType(`site-point:${stMiddle}:elevation`, '2000 mm');
const stLow = await until(() => stFilled(stTile), (got) => got.all.length < stHalf.all.length, 'the server fills the tile with its lower middle');
await stAgrees(anna, stTile, stLow);
await stAgrees(ben, stTile, stLow);
await anna.waitForFunction(([px, py]) => window.spare.sitePanel.points?.some(([a, b, z]) => a === px * 6400 && b === py * 6400 && z === 2000 * 6400), [stX, stY]);
pass("Anna lowers the middle point to 2 m: both pages draw the server's contours, and her palette holds it");

// A point added in the palette's last row, and taken off again by its Delete.
await anna.waitForSelector(stField('site-new:x'));
await anna.locator(stField('site-new:x')).fill(`${stX + 1500} mm`);
await anna.locator(stField('site-new:y')).fill(`${stY} mm`);
await anna.locator(stField('site-new:elevation')).fill('1 m');
await anna.click('#pv-side [data-act="stacksitepointadd"]');
await anna.waitForFunction(() => window.spare.sitePanel.points?.length === 6);
const stSix = await until(() => stFilled(stTile), (got) => got.faces > stLow.faces, 'the server fills the tile with the sixth point');
await stAgrees(anna, stTile, stSix);
await stAgrees(ben, stTile, stSix);
pass('Anna adds a point at 1 m from the palette: both pages draw the ground through it');
const stAdded = await stRow(stX + 1500, stY);
await anna.click(`#pv-side [data-act="stacksitepointdelete"][data-a="${stAdded}"]`);
await anna.waitForFunction(() => window.spare.sitePanel.points?.length === 5);
await stAgrees(anna, stTile, stLow);
await stAgrees(ben, stTile, stLow);
pass('her Delete on its row takes it off again: both pages draw the contours as before');

// Simplify surface: at 50 mm the middle point, 2 m above the ground its four neighbours make,
// stays, and the server says so in words; at 3 m it goes, and the ground is the two triangles of
// the four corners; her undo puts it back.
await anna.locator(stField('site-accuracy')).fill('50 mm');
await anna.click('#pv-side [data-act="stacksitesimplify"]');
await anna.waitForSelector(`#pv-side [data-problem="site:${stId}"]`);
const stKept = await anna.locator(`#pv-side [data-problem="site:${stId}"]`).textContent();
check(
  stKept === 'Ground: no point can go at that accuracy: every one would leave the ground more than 50 mm from it.',
  `at 50 mm Simplify surface keeps every point, in the server's words: "${stKept}"`,
);
await anna.locator(stField('site-accuracy')).fill('3 m');
await anna.click('#pv-side [data-act="stacksitesimplify"]');
await anna.waitForFunction(() => window.spare.sitePanel.points?.length === 4);
const stFlat = await until(() => stFilled(stTile), (got) => got.faces === 2, 'the server fills the tile with the four corners alone');
await stAgrees(anna, stTile, stFlat);
await stAgrees(ben, stTile, stFlat);
pass('at 3 m Simplify surface takes the middle point away: both pages draw the ground of the four corners');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.simplify');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => window.spare.sitePanel.points?.length === 5);
await stAgrees(anna, stTile, stLow);
await stAgrees(ben, stTile, stLow);
pass('her undo puts the middle point back: both pages draw the contours as before');

// A point 3 km off: the server keeps the site in many cells, and each page loads only the tiles
// in its view, the first drawn as the server fills it now.
await anna.evaluate(([site, x, y]) => window.spare.edit('site.point', { element: site, x: `${x} mm`, y: `${y} mm`, elevation: '0' }), [stId, stX + 3000000, stY]);
const stMany = await until(() => stServerTiles(stId), (got) => got.length > 50, 'the server keeps the site in many cells');
const stFar = await until(() => stFilled(stTile), (got) => got.all.join() !== stLow.all.join() || got.faces !== stLow.faces, 'the server fills the first tile again');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await stAgrees(page, stTile, stFar);
  const held = await stTilesOf(page, stId);
  check(held.length > 0 && held.length <= 9 && held.every((id) => stMany.includes(id)), `${name}'s page holds ${held.length} of the site's ${stMany.length} tiles, those in its view`);
}
await anna.evaluate(([site, x, y]) => window.spare.edit('site.point.delete', { element: site, x: `${x} mm`, y: `${y} mm` }), [stId, stX + 3000000, stY]);
await until(() => stServerTiles(stId), (got) => got.length === 1, 'the server keeps the site in one cell again');
await stAgrees(anna, stTile, stLow);
await stAgrees(ben, stTile, stLow);
pass('the point taken off again, the site is one tile in both pages, drawn as before');

// A thickness of zero is refused, in the server's words beside the fields, and nothing changes.
await stType('site-thickness', '0');
await anna.waitForSelector(`#pv-side [data-problem="site:${stId}"]`);
const stRefused = await anna.locator(`#pv-side [data-problem="site:${stId}"]`).textContent();
check(stRefused === "Ground: a site's thickness is above zero and at most 1000000 mm", `a thickness of zero is refused in the server's words: "${stRefused}"`);
check(
  (await anna.evaluate((id) => window.spare.sites.get(id).record.recipe.args.thickness, stId)) === 'length:q0:6400000',
  'and the site keeps its thickness of 1 m',
);

// A new name is kept.
await stType('site-name', 'Lot 7');
for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.sites.get(id)?.record.name === 'Lot 7', stId);
pass('Anna renames the site, and both pages hold the new name');

// Delete site takes it away in both pages, and her undo puts it back.
await anna.click('#pv-side [data-act="stacksitedelete"][data-key="site-delete"]');
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id) && !window.spare.sites.has(id.split('.t.')[0]), stTile);
pass("Anna's Delete site takes the site away, in both pages");
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.delete');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await stAgrees(anna, stTile, stLow);
await stAgrees(ben, stTile, stLow);
pass('her undo puts it back, with the same contours, in both pages');

// A fresh load, on the plan it opens on, draws the same contours.
const stFresh = await signIn('anna');
await stAgrees(stFresh, stTile, stLow);
pass('a fresh load draws the site with the same contours, on the plan it opens on');
await stFresh.context().close();
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the site's included, matches the server's`);
}

// Every plan ends as it began.
await anna.evaluate((id) => window.spare.edit('site.delete', { element: id }), stId);
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id), stTile);

