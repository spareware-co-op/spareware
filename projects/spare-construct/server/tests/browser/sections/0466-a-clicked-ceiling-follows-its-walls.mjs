console.log('\n   A clicked ceiling follows its walls');
// Covers: crates/construct-api/src/cloud/ties.rs crates/construct-api/src/cloud/commands.rs
//   crates/construct-api/src/cloud/ceilings.rs crates/construct-slabs/src/ties.rs crates/construct-slabs/src/ceiling.rs
//   crates/construct-regen/src/wall_plan.rs
// A ceiling placed in a room by a point follows the room's walls (piece A173; the other program's
// Automatic Ceiling read 12 Dec 2026). On Level 1, in the strip the shape-edited ceilings' section
// draws in, four 200 mm walls make a 3 m by 1.8 m box and a ceiling is placed in it by a point:
// both pages draw its outline on the walls' inner faces, its east side at 9900. Anna moves the east
// wall 500 mm east: both pages draw the ceiling's east side at 10400, in the same entry; her undo
// takes both back to 9900. Then the ceiling and the walls are deleted, so the plan ends as it began.
{
  for (const page of [anna, ben]) {
    await page.click('#b-disc');
    await page.click('#disc-menu [data-a="architecture"]');
    await page.waitForSelector('#browser [data-act="view"][data-a="l1"]');
    await page.click('#browser [data-act="view"][data-a="l1"]');
    await page.waitForFunction(() => window.spare.level === '1');
  }
  await anna.evaluate(() => ACT.seltool());
  const tfWalls = {
    'W-tfs': [[7000, -2300], [10000, -2300]],
    'W-tfe': [[10000, -2300], [10000, -500]],
    'W-tfn': [[10000, -500], [7000, -500]],
    'W-tfw': [[7000, -500], [7000, -2300]],
  };
  await anna.evaluate((walls) => {
    for (const [element, [start, end]] of Object.entries(walls)) {
      window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', start: start.map((v) => `${v} mm`), end: end.map((v) => `${v} mm`), level: '1', height: '2700 mm' });
    }
  }, tfWalls);
  await anna.waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.fill) && window.spare.pending.length === 0, Object.keys(tfWalls), { timeout: 30000 });
  await anna.evaluate(() => window.spare.edit('ceiling.create', { element: 'C-tf', type: 'ceiling-plaster-13', level: '1', offset: '2600 mm', at: ['8500 mm', '-1400 mm'] }));
  // The ceiling's east side, in millimetres, as a page draws it: the largest x of its outline as the server filled it.
  const tfEast = (want) =>
    Promise.all(
      [anna, ben].map((page) =>
        page
          .waitForFunction(
            (x) => {
              const loops = window.spare.elements.get('C-tf')?.fill?.recipe?.args?.loops;
              const east = loops ? Math.max(...loops[0].map((corner) => Number(corner.at[0]) / 6400)) : null;
              return east === x;
            },
            want,
            { timeout: 30000 },
          )
          .then(() => true, () => false),
      ),
    );
  check((await tfEast(9900)).every(Boolean), 'a ceiling placed in the box by a point is drawn in both pages on the walls’ inner faces, its east side at 9900');
  await anna.evaluate(() => window.spare.edit('modify.move', { elements: ['W-tfe'], by: ['500 mm', '0 mm'] }));
  check((await tfEast(10400)).every(Boolean), 'Anna moves the east wall 500 mm east, and both pages draw the ceiling’s east side at 10400');
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  await anna.click('#qat [aria-label="Undo"]');
  check((await tfEast(9900)).every(Boolean), 'her undo takes the wall and the ceiling back together: its east side at 9900 in both pages');

  // The ceiling and the walls deleted, so the plan ends as it began.
  for (const id of ['C-tf', ...Object.keys(tfWalls)]) {
    await anna.evaluate((one) => window.spare.edit('element.delete', { element: one }), id);
    for (const page of [anna, ben]) await page.waitForFunction((one) => !window.spare.elements.has(one), id, { timeout: 30000 });
  }
  pass('the ceiling and its four walls are deleted again, in both pages');
}
