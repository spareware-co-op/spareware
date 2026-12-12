console.log('\n   The Wall Joins tool');
// Covers: app/tools/modify/wall-joins.js crates/construct-walls/src/joining.rs
//   crates/construct-regen/src/joins.rs crates/construct-api/src/cloud/walls.rs
// Anna makes a level of her own, opens its plan on bare paper past everything drawn, and draws an L
// of a concrete wall and a stud partition, and a second partition from the middle of the concrete
// wall (a T). She starts Wall Joins from the Modify tab's Geometry panel: a square follows the
// pointer to the corner; a click picks it, and the panel names its two walls and the wall the
// server runs through. Next makes the other wall run through, Previous the first again, each read
// from both pages' records and the server's filling. Mitre greys Previous and Next and leaves no wall
// running through; Square off and Butt are kept. Don't clean join strokes both walls whole along each
// other in Ben's plan, the joint itself as made; Use view setting takes it away. Disallow join
// unjoins the corner, both walls' ends in one edit, which one undo takes back. At the T there is no
// kind to choose, and its display is kept. Every body is the server's in both browsers.
const wjLevel = { level: 'WJ-L', name: 'Joins deck', elevation: '60000 mm' };
const wjPlan = 'V-wj';
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), wjLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === wjLevel.level), 'the joins deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Joins deck plan', level }),
  [wjPlan, wjLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === wjPlan), "the joins deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Joins deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, wjPlan);
  await page.waitForSelector('#pv-canvas svg');
  await page.click('.rb-nav [data-act="zoom"][data-a="fit"]');
}
await anna.waitForTimeout(300);
// Bare paper: the middle of each plan panned, by middle drags, 8 m past the right of everything drawn.
const wjBeyond = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const toModel = (sx, sy) => {
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse());
  };
  let right = 0;
  for (const g of svg.querySelectorAll('[data-id], [data-datum], [data-detail], [data-section], .secmark, .dim, .spot-mark, .note')) {
    const box = g.getBoundingClientRect();
    if (box.width === 0 && box.height === 0) continue;
    right = Math.max(right, toModel(box.right, box.top).x, toModel(box.left, box.top).x);
  }
  const shown = document.querySelector('#pv-canvas').getBoundingClientRect();
  const middle = toModel(shown.x + shown.width / 2, shown.y + shown.height / 2);
  return [Math.ceil((right + 8000) / 500) * 500, Math.round(middle.y / 500) * 500];
});
for (const page of [anna, ben]) {
  await page.evaluate(() => document.activeElement?.blur());
  const pane = await page.locator('#pv-canvas').boundingBox();
  const middle = { x: pane.x + pane.width / 2, y: pane.y + pane.height / 2 };
  for (let drags = 0; drags < 20; drags += 1) {
    const at = await onPlan(page, ...wjBeyond);
    const [dx, dy] = [at.x - middle.x, at.y - middle.y];
    if (Math.abs(dx) < 20 && Math.abs(dy) < 20) break;
    const step = Math.min(1, (0.4 * Math.min(pane.width, pane.height)) / Math.hypot(dx, dy));
    await page.mouse.move(middle.x, middle.y);
    await page.mouse.down({ button: 'middle' });
    await page.mouse.move(middle.x - dx * step, middle.y - dy * step, { steps: 6 });
    await page.mouse.up({ button: 'middle' });
  }
}
// The L and the T, from the plan's middle: the concrete wall W-wj1 (0, 0) to (3000, 0), the
// partition W-wj2 on from its end to (3000, 2000), and the partition W-wj3 from the concrete wall's
// middle (1500, 0) down to (1500, -1500).
const [wjX, wjY] = wjBeyond;
await anna.evaluate(
  ([level, x, y]) => {
    const at = (cx, cy) => [`${x + cx} mm`, `${y + cy} mm`];
    window.spare.edit('wall.draw', { element: 'W-wj1', type: 'wall-concrete-200', level, start: at(0, 0), end: at(3000, 0), height: '3000 mm' });
    window.spare.edit('wall.draw', { element: 'W-wj2', type: 'wall-partition-stud-90', level, start: at(3000, 0), end: at(3000, 2000), height: '3000 mm' });
    window.spare.edit('wall.draw', { element: 'W-wj3', type: 'wall-partition-stud-90', level, start: at(1500, 0), end: at(1500, -1500), height: '3000 mm' });
  },
  [wjLevel.level, wjX, wjY],
);
// What a page holds of a wall: its record's joining (less when each end came), and its filling's joins.
const wjHeld = (page, id) =>
  page.evaluate((one) => {
    const piece = window.spare.elements.get(one);
    const joining = { ...(piece?.el.recipe.args.joining ?? {}) };
    delete joining.arrived;
    const joins = piece?.fill?.recipe?.args?.joins ?? {};
    const lines = joins.lines ?? {};
    const strokes = (lines.outline ?? []).length + (lines.layers ?? []).flat().flat().length;
    return { joining, with: joins.with ?? [], through: joins.through ?? {}, strokes, layers: JSON.stringify(joins.layers ?? null) };
  }, id);
// Waits until `test` holds of what both pages hold of wall `id`, then checks it, naming what they hold.
const wjBoth = async (id, test, label) => {
  for (const page of [anna, ben]) {
    let held = null;
    for (let tries = 0; tries < 150; tries += 1) {
      held = await wjHeld(page, id);
      if (test(held)) break;
      await page.waitForTimeout(200);
    }
    check(test(held), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify({ ...held, layers: undefined })})`);
  }
};
await wjBoth('W-wj1', (h) => h.with.includes('W-wj2') && h.with.includes('W-wj3') && h.through['W-wj2'], 'the concrete wall is joined at its corner and at its T');
await wjBoth('W-wj2', (h) => h.with.includes('W-wj1'), 'and the partition at the corner is joined to it');
const wjDefault = (await wjHeld(anna, 'W-wj1')).through['W-wj2'];

// Wall Joins, from the Modify tab's Geometry panel.
await anna.locator('#ribbon [data-rb-tab="mod"]').click();
await anna.locator('#ribbon [data-rb-body="mod"] [data-act="dtool"][data-a="architecture:wall-joins"]').click();
await anna.waitForFunction(() => S.tool === 'wall-joins');
pass("Wall Joins starts from the Modify tab's Geometry panel");
const wjCorner = await onPlan(anna, wjX + 3000, wjY);
await anna.mouse.move(wjCorner.x + 6, wjCorner.y + 4);
await anna.waitForSelector(`#pv-canvas [data-wall-joint="hover"][data-at="${wjX + 3000},${wjY}"]`, { state: 'attached' });
pass('a square marks the corner under the pointer');
await anna.mouse.click(wjCorner.x + 6, wjCorner.y + 4);
await anna.waitForSelector(`#pv-canvas [data-wall-joint="picked"][data-at="${wjX + 3000},${wjY}"]`, { state: 'attached' });
await anna.waitForSelector('#pv-side [data-wall-joins-walls="W-wj1,W-wj2"]');
check(
  (await anna.locator('#pv-side [data-wall-joins-through]').getAttribute('data-wall-joins-through')) === wjDefault &&
    (await anna.locator('#pv-side [data-key="wall-joins-butt"]').getAttribute('aria-pressed')) === 'true',
  `a click picks the corner: the panel names its two walls, Butt, and the wall the server runs through (${wjDefault})`,
);
const wjOther = wjDefault === 'W-wj1' ? 'W-wj2' : 'W-wj1';
const wjPress = async (key) => {
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  await anna.click(`#pv-side [data-key="wall-joins-${key}"]:not([disabled])`);
};
await wjPress('next');
await wjBoth(
  'W-wj1',
  (h) => h.joining.with?.['W-wj2']?.first === wjOther && h.joining.with['W-wj2'].kind === 'butt' && h.through['W-wj2'] === wjOther,
  `Next: ${wjOther} runs through, kept by W-wj1 as a butt, and the server runs it through`,
);
await anna.waitForSelector(`#pv-side [data-wall-joins-through="${wjOther}"]`);
await wjPress('previous');
await wjBoth('W-wj1', (h) => h.joining.with?.['W-wj2']?.first === wjDefault && h.through['W-wj2'] === wjDefault, `Previous: ${wjDefault} runs through again`);
await wjPress('mitre');
await wjBoth('W-wj1', (h) => h.joining.with?.['W-wj2']?.kind === 'mitre' && !('first' in h.joining.with['W-wj2']) && !h.through['W-wj2'], 'Mitre is kept, with no wall running through');
await anna.waitForSelector('#pv-side [data-key="wall-joins-next"][disabled]');
check(await anna.locator('#pv-side [data-key="wall-joins-previous"]').isDisabled(), 'and a mitre greys Previous and Next');
await wjPress('square-off');
await wjBoth('W-wj1', (h) => h.joining.with?.['W-wj2']?.kind === 'square-off' && h.through['W-wj2'], 'Square off is kept');
await wjPress('butt');
await wjBoth('W-wj1', (h) => h.joining.with?.['W-wj2']?.kind === 'butt', 'Butt is kept');
// Don't clean join: both walls stroked whole along each other, the joint as made.
const wjClean = { one: await wjHeld(ben, 'W-wj1'), two: await wjHeld(ben, 'W-wj2') };
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.locator('#pv-side [data-key="wall-joins-display"]').selectOption('dont-clean');
await wjBoth(
  'W-wj1',
  (h) => h.joining.display?.['W-wj2'] === 'dont-clean' && h.strokes > wjClean.one.strokes && h.layers === wjClean.one.layers,
  "Don't clean join is kept, and the concrete wall's plan strokes more lines, its pieces as made",
);
await wjBoth('W-wj2', (h) => h.strokes > wjClean.two.strokes && h.layers === wjClean.two.layers, "and so does the partition's");
await shot(ben, 'ben-wall-joins-dont-clean');
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.locator('#pv-side [data-key="wall-joins-display"]').selectOption('view');
await wjBoth('W-wj1', (h) => !h.joining.display && h.strokes === wjClean.one.strokes, 'Use view setting takes it away: the plan cleans it again');
// Disallow join: both ends in one edit, one undo.
await wjPress('disallow');
await wjBoth('W-wj1', (h) => (h.joining.disallow ?? []).includes('end') && !h.with.includes('W-wj2'), "Disallow join: the concrete wall's end disallows joins and the corner is not joined");
await wjBoth('W-wj2', (h) => (h.joining.disallow ?? []).includes('start'), "and the partition's start too, in the same edit");
check((await anna.locator('#pv-side [data-key="wall-joins-allow"]').getAttribute('aria-pressed')) === 'false', 'the panel shows Disallow join');
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await wjBoth('W-wj1', (h) => !h.joining.disallow && h.with.includes('W-wj2'), 'one undo joins the corner again');
await wjBoth('W-wj2', (h) => !h.joining.disallow, "and allows the partition's start again");
// The T: no kind to choose; its display is kept.
const wjTee = await onPlan(anna, wjX + 1500, wjY);
await anna.mouse.click(wjTee.x + 4, wjTee.y + 6);
await anna.waitForSelector('#pv-side [data-wall-joins-walls="W-wj3,W-wj1"]');
check(await anna.locator('#pv-side [data-key="wall-joins-butt"]').isDisabled(), 'at the T there is no kind to choose');
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.locator('#pv-side [data-key="wall-joins-display"]').selectOption('clean');
await wjBoth('W-wj1', (h) => h.joining.display?.['W-wj3'] === 'clean', 'the T keeps Clean join, by the concrete wall (the lower ID)');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through the Wall Joins tool matches the server's`);
}
