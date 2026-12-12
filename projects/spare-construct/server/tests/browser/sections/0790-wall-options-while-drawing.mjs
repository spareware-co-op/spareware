console.log('\n   Wall options while drawing');
// Covers: app/tools/architecture/wall.js crates/construct-api/src/cloud/walls.rs
// The Wall tool's options while drawing (piece A243, construct-standard 02-walls.md part B). Anna
// makes two levels of her own and opens the lower one's plan, on bare paper. With Chain ticked,
// three clicks draw two walls that meet, and join, at their corner; Esc ends the chain and keeps
// the tool, a second Esc ends the tool. Then, before the first click, a base offset of 300 mm, a
// top offset of -200 mm from the level above, the exterior finish face as the location line, Join
// Status Disallow and Chain off: from the first click the offsets, the top and the location line
// are greyed; two clicks draw one wall that holds each of them, joined to nothing, and the tool
// waits for a new start. Each read exactly from the records both pages hold; every body is the
// server's in both browsers.
const woLevel = { level: 'WO-L', name: 'Wall deck', elevation: '60000 mm' };
const woAbove = { level: 'WO-L2', name: 'Wall deck roof', elevation: '63000 mm' };
const woPlan = 'V-wo';
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
}
for (const level of [woLevel, woAbove]) {
  await anna.evaluate((args) => window.spare.edit('level.create', args), level);
  await until(() => asAnna('levels'), (all) => all.some((l) => l.id === level.level), `the level ${level.name} is made`);
}
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Wall deck plan', level }),
  [woPlan, woLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === woPlan), "the wall deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Wall deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, woPlan);
  await page.waitForSelector('#pv-canvas svg');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
}
await anna.keyboard.press('Escape');
const woClick = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
};
// Bare paper: zoomed to fit, then panned by middle drags until the plan's middle is 8 m past the
// right of everything drawn (the model's grid lines and the earlier sections' marks are on every
// plan), as section 0780 does.
for (const page of [anna, ben]) await page.click('.rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForTimeout(300);
const woBeyond = await anna.evaluate(() => {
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
const woPanTo = async (page, [mx, my]) => {
  await page.evaluate(() => document.activeElement?.blur());
  const pane = await page.locator('#pv-canvas').boundingBox();
  const middle = { x: pane.x + pane.width / 2, y: pane.y + pane.height / 2 };
  for (let drags = 0; drags < 20; drags += 1) {
    const at = await onPlan(page, mx, my);
    const [dx, dy] = [at.x - middle.x, at.y - middle.y];
    if (Math.abs(dx) < 20 && Math.abs(dy) < 20) return;
    const most = 0.4 * Math.min(pane.width, pane.height);
    const step = Math.min(1, most / Math.hypot(dx, dy));
    await page.mouse.move(middle.x, middle.y);
    await page.mouse.down({ button: 'middle' });
    await page.mouse.move(middle.x - dx * step, middle.y - dy * step, { steps: 6 });
    await page.mouse.up({ button: 'middle' });
  }
  const left = await onPlan(page, mx, my);
  check(false, `${page === anna ? "Anna's" : "Ben's"} plan pans to ${mx}, ${my} (it is at ${Math.round(left.x)}, ${Math.round(left.y)} on screen)`);
};
for (const page of [anna, ben]) await woPanTo(page, woBeyond);
// The corner the section's points are from: the plan's middle less 1.5 m each way, on 500 mm.
const [woX, woY] = [woBeyond[0] - 1500, woBeyond[1] - 1500];

// The walls a page holds that were not there before, by their ends in model millimetres.
const woKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const woWalls = (page) =>
  page.evaluate((known) => {
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    return [...window.spare.elements.values()]
      .filter((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id) && p.shape)
      .map((p) => {
        const { start, end, joining } = p.el.recipe.args;
        const { x, y } = p.el.placement;
        return {
          id: p.el.id,
          ends: [[mm(start[0]) + x, mm(start[1]) + y], [mm(end[0]) + x, mm(end[1]) + y]],
          joined: p.fill?.recipe?.args?.joins?.with ?? [],
          joining: joining ?? null,
          props: p.el.props,
        };
      });
  }, woKnown);
// Waits until both pages hold new walls for which `ok` holds; the walls, as Anna's page holds them.
const woWait = async (ok, label) => {
  let got = [];
  for (const page of [anna, ben]) {
    for (let tries = 0; tries < 150; tries += 1) {
      got = await woWalls(page);
      if (ok(got)) break;
      await page.waitForTimeout(200);
    }
    check(ok(got), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got.map(({ id, ends, joined, joining }) => ({ id, ends, joined, joining })))})`);
  }
  return woWalls(anna);
};
const woAt = (ends, want) => ends.every((p, j) => p.every((v, i) => Math.abs(v - want[j][i]) < 0.01));

// Chain: three clicks, two walls meeting and joined at their corner.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
// Chain is on when the page opens; the earlier sections, which draw their walls one at a time,
// turned it off, so Anna ticks it.
await anna.locator('#pv-side [data-key="wall-chain"]').check();
check(await anna.evaluate(() => window.spare.wallTool.chain === true), 'Anna ticks Chain');
check(
  await anna.evaluate(() => ['wall-pick-offset', 'wall-radius', 'wall-radius-value'].every((key) => document.querySelector(`#pv-side [data-key="${key}"]`)?.disabled)),
  'Offset and Radius are shown greyed: not built until the other program is read',
);
await woClick(anna, woX, woY);
await woClick(anna, woX + 3000, woY);
await woClick(anna, woX + 3000, woY + 2000);
const woL = [
  [[woX, woY], [woX + 3000, woY]],
  [[woX + 3000, woY], [woX + 3000, woY + 2000]],
];
const woChain = await woWait(
  (got) => got.length === 2 && woL.every((want) => got.some((w) => woAt(w.ends, want))) && got.every((w) => w.joined.length === 1),
  'with Chain, three clicks draw two walls meeting at their corner, joined there, in both browsers',
);
check(await anna.evaluate(() => S.tool === 'wall' && Boolean(S.pend)), 'and the chain goes on from the second wall\'s end');
await anna.keyboard.press('Escape');
check(await anna.evaluate(() => S.tool === 'wall' && !S.pend), 'Esc ends the chain and keeps the tool');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
pass('a second Esc ends the tool');

// The options, each set before the first click, and Chain off.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
await anna.locator('#pv-side [data-key="wall-offset"]').fill('300 mm');
await anna.locator('#pv-side [data-key="wall-offset"]').press('Enter');
// The top kept from an earlier section may be a height: Anna picks the level above.
await anna.selectOption('#pv-side select[data-key="wall-top"]', woAbove.level);
await anna.waitForSelector('#pv-side [data-key="wall-top-offset"]');
await anna.locator('#pv-side [data-key="wall-top-offset"]').fill('-200 mm');
await anna.locator('#pv-side [data-key="wall-top-offset"]').press('Enter');
await anna.selectOption('#pv-side [data-key="wall-line"]', 'exterior-finish-face');
await anna.selectOption('#pv-side [data-key="wall-joins"]', 'disallow');
await anna.locator('#pv-side [data-key="wall-chain"]').uncheck();
await woClick(anna, woX, woY + 3000);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-key="wall-offset"]')?.disabled === true);
const woGreyed = await anna.evaluate(() => ['wall-offset', 'wall-top', 'wall-top-offset', 'wall-line'].map((key) => document.querySelector(`#pv-side [data-key="${key}"]`)?.disabled));
check(woGreyed.every(Boolean), `from the first click the offsets, the top and the location line are greyed (${JSON.stringify(woGreyed)})`);
await woClick(anna, woX + 3000, woY + 3000);
const woOne = await woWait(
  (got) => got.length === 3 && got.some((w) => woAt(w.ends, [[woX, woY + 3000], [woX + 3000, woY + 3000]])),
  'with Chain off, two clicks draw one wall, in both browsers',
);
check(await anna.evaluate(() => S.tool === 'wall' && !S.pend), 'and the tool waits for a new start');
const woNew = woOne.find((w) => !woChain.some((c) => c.id === w.id));
const woMm = (text) => Number(String(text).split(':').pop()) / 6400;
check(woMm(woNew.props['@level.offset']) === 300, `the wall's base offset is 300 mm (${woNew.props['@level.offset']})`);
check(String(woNew.props['@top.level']).includes(woAbove.level) && woMm(woNew.props['@top.offset']) === -200, `its top is the level above, -200 mm (${woNew.props['@top.level']}, ${woNew.props['@top.offset']})`);
check(String(woNew.props['wall.location-line']).endsWith('exterior-finish-face'), `its location line is the exterior finish face (${woNew.props['wall.location-line']})`);
check(JSON.stringify(woNew.joining) === JSON.stringify({ disallow: ['start', 'end'] }), `joins are disallowed at both its ends (${JSON.stringify(woNew.joining)})`);
check(woNew.joined.length === 0, 'and it is joined to nothing');
// The options back to their defaults for whatever comes after.
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
await anna.locator('#pv-side [data-key="wall-offset"]').fill('0 mm');
await anna.locator('#pv-side [data-key="wall-offset"]').press('Enter');
await anna.locator('#pv-side [data-key="wall-top-offset"]').fill('0 mm');
await anna.locator('#pv-side [data-key="wall-top-offset"]').press('Enter');
await anna.selectOption('#pv-side [data-key="wall-line"]', 'wall-centre');
await anna.selectOption('#pv-side [data-key="wall-joins"]', 'allow');
await anna.locator('#pv-side [data-key="wall-chain"]').check();
await anna.keyboard.press('Escape');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through the wall options matches the server's`);
}
