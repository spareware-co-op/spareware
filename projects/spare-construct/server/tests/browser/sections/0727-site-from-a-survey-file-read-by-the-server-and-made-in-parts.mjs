console.log('\n   Site from a survey file, read by the server and made in parts');
// Covers: app/tools/architecture/site.js app/connect.css crates/construct-survey/
//   crates/construct-api/src/cloud/survey.rs crates/construct-api/src/cloud/site.rs
//   server/src/survey.rs
// Anna picks a survey file in the Site tool: 52,900 points a metre apart in a 230 m square round
// her plan's middle, rising 40 mm a metre one way and 20 mm the other, as north, east and
// elevation columns in millimetres, written in the coordinates of the survey point the spots
// above set. The server's read shows the file's first rows to pick the columns from; with east,
// north and elevation picked and no unit, the server's words ask for one; in millimetres the
// file's one group is listed and kept, and the server places every point, the first where it was
// written. Make site sends a site.create of the first 50,000 and a site.points of the 2,900 more:
// both pages hold the site and draw the tile at her plan's middle, inside the site so with no edge,
// with the server's contours. Her
// undo takes the second part away and a second the site, in both pages; two redos put it back,
// drawn as before. The site is deleted so every plan ends as it began.
// The tile at her plan's middle lies wholly inside the survey's 230 m square, so the site's edge
// does not run through its cell (stAgrees waits for that edge, which 0725's 6 m site always has):
// a page draws its ground and exactly the server's contours there, and no edge.
const suvAgrees = (page, id, want) =>
  page.waitForFunction(
    ([selector, all, major]) => {
      const lines = [...document.querySelectorAll(`${selector} .site-contour`)];
      return (
        document.querySelector(`${selector} .site-hit`) !== null &&
        document.querySelector(`${selector} .site-outline`) === null &&
        lines.map((l) => l.dataset.elevation).join() === all.join() &&
        lines.filter((l) => l.classList.contains('major')).map((l) => l.dataset.elevation).join() === major.join()
      );
    },
    [stGroup(id), want.all, want.major],
  );
const suvSurvey = (await slListed(slPlan)).survey;
const suvSteps = (text) => Number(String(text).split(':').pop());
check(suvSurvey.set && suvSteps(suvSurvey.angle) === 0, 'the survey point the spots set reads true north along the plan');
const [suvAtX, suvAtY] = [suvSteps(suvSurvey.at.x) / 6400, suvSteps(suvSurvey.at.y) / 6400];
const [suvNorth, suvEast] = [suvSteps(suvSurvey.north) / 6400, suvSteps(suvSurvey.east) / 6400];
const [suvX0, suvY0, suvSide] = [stX - 115000, stY - 115000, 230];
let suvCsv = 'North,East,Elevation\n';
for (let a = 0; a < suvSide; a += 1) {
  for (let b = 0; b < suvSide; b += 1) {
    const [x, y] = [suvX0 + a * 1000, suvY0 + b * 1000];
    suvCsv += `${suvNorth + y - suvAtY},${suvEast + x - suvAtX},${a * 40 + b * 20}\n`;
  }
}
await anna.locator('#ribbon [role="tab"]', { hasText: /^Site$/ }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:site"]');
await anna.waitForSelector(stField('site-tool-name'));
await stType('site-tool-name', 'Survey');
await anna.locator('#pv-side input[data-key="site-file"]').setInputFiles({ name: 'survey.csv', mimeType: 'text/csv', buffer: Buffer.from(suvCsv) });
await anna.waitForSelector('#dlg [data-import-peek]');
check((await anna.locator('#dlg [data-import-peek] tr').count()) === 11, "the server's read shows the file's first ten rows, under their column numbers");
for (const [key, column] of [['east', '2'], ['north', '1'], ['elevation', '3']]) await anna.selectOption(`#dlg select[data-key="import:${key}"]`, column);
await anna.waitForSelector('#dlg [data-import-words]');
const suvAsk = await anna.locator('#dlg [data-import-words]').textContent();
check(suvAsk === "Name the unit the file's lengths are in: mm, cm, m, km, in, ft, usft or mi.", `with no unit named, the server's words ask for one: "${suvAsk}"`);
await anna.selectOption('#dlg select[data-key="import:unit"]', 'mm');
await anna.waitForFunction(() => window.spare.siteImport.reading?.placed?.points.length === 52900 && !window.spare.siteImport.asking);
check((await anna.locator('#dlg [data-import-groups] input:checked').count()) === 1, "in millimetres, the file's one group is listed and kept");
check((await anna.locator('#dlg [data-import-placed]').getAttribute('data-import-placed')) === '52900', 'the server places all 52,900 points, drawn in the dialog');
const suvFirst = await anna.evaluate(() => window.spare.siteImport.reading.placed.points[0]);
check(suvFirst[0] === suvX0 * 6400 && suvFirst[1] === suvY0 * 6400 && suvFirst[2] === 0, `the first point lands where it was written, through the survey point: ${suvFirst}`);
await anna.click('#dlg-f [data-act="stacksiteimportmake"]');
check(
  await anna.evaluate(() => !document.querySelector('#pv-side').contains(document.activeElement)),
  'Make site closes the dialog and the focus is not handed back to a field of the palette, so the palette draws the send part by part',
);
await anna.waitForSelector('#pv-side [data-site-import-sent="2"][data-site-import-parts="2"]', { timeout: 120000 });
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.points');
const suvHeld = () => [...window.spare.sites.entries()].find(([, held]) => held.record.name === 'Survey')?.[0];
for (const page of [anna, ben]) await page.waitForFunction(suvHeld);
const suvId = await anna.evaluate(suvHeld);
const suvTile = `${suvId}.t.${Math.floor(stX / 50000)}_${Math.floor(stY / 50000)}`;
await until(() => stServerTiles(suvId), (got) => got.includes(suvTile), "the server keeps the survey's site with a tile at her plan's middle");
const suvFill = await until(() => stFilled(suvTile), (got) => got.all.length > 0, 'the server fills that tile with contours');
await suvAgrees(anna, suvTile, suvFill);
await suvAgrees(ben, suvTile, suvFill);
pass(`Make site sends the survey in two parts: both pages hold the site and draw the server's ${suvFill.all.length} contours at her plan's middle`);
await shot(ben, 'ben-site-survey');

await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'site.create');
for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.sites.has(id), suvId);
pass("Anna's undo takes the second part away, and the site stays in both pages");
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForFunction(([id, tile]) => !window.spare.sites.has(id) && !window.spare.elements.has(tile), [suvId, suvTile]);
pass('a second undo takes the site away, in both pages');
// A redo is an entry of its own: the steps name it (edit.redo) on top of the undo list, and the
// undo it redid (edit.undo) on top of the redo list, as for every tool.
const suvRedone = (after) =>
  anna
    .waitForFunction(
      (seq) => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'edit.redo' && window.spare.steps.undo.seq > seq && window.spare.steps,
      after,
    )
    .then((handle) => handle.jsonValue());
const suvBefore = await anna.evaluate(() => window.spare.head);
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
const suvFirstRedo = await suvRedone(suvBefore);
check(suvFirstRedo.redo?.cmd === 'edit.undo', "her first redo puts the site back and leaves the second part's undo to redo");
for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.sites.has(id), suvId);
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
const suvSecondRedo = await suvRedone(suvFirstRedo.undo.seq);
check(!suvSecondRedo.redo, 'her second redo puts the second part back, and nothing is left to redo');
await suvAgrees(anna, suvTile, suvFill);
await suvAgrees(ben, suvTile, suvFill);
pass('two redos put it back, drawn as before, in both pages');
await anna.evaluate((id) => window.spare.edit('site.delete', { element: id }), suvId);
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.sites.has(id), suvId);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

