console.log("\n   A wall's shape arrows in a section");
// Covers: app/tools/architecture/wall-shape.js app/tools/architecture/wall-constraints.js app/connect.css
//   app/tools/views/sectionview.js app/tools/modify/wall-grips.js app/core/plan.js
//   crates/construct-api/src/cloud/walls/reach.rs crates/construct-modify/ crates/construct-drawing/
// Anna draws a section across the plan below the Concrete 200 wall, looking at it, and opens it.
// The other program's shape arrows (read in it, 2027, 12 Dec 2026): a press on the wall's lines
// chooses it, its properties the palette; four arrows out from the middle of its edges, top, base and
// each end, its length above it to a tenth (3000.0) and no height beside it while its top is on
// Level 2. She drags the
// top arrow up about 300: its Top Offset is what she dragged and its top rises that much. The base
// arrow down about 200: its Base Offset is that, and its top stays where it was. She makes its top
// Unconnected in the palette: its height shows beside it, and the top arrow now changes its
// Unconnected Height. The right end arrow, about 500 to the right: its line runs on along itself, its
// other end and its line as they were. The top dragged down through its base is refused in the
// server's words, in its Constraints. Ben's page holds each. Five undos leave the wall as it was.
// The stand-in server draws no sections: only the kernel's run drags the arrows.
const shapeKernel = process.env.STACK_GEOMETRY === 'kernel';
const shapeWallAsItWas = await recordOn(anna, layeredId);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-rb-body="view"] [data-act="dtool"][data-a="architecture:section"]');
await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
// At y 8800, between the house's north wall (its line at 7900, its veneer past 8000) and the wall:
// a section in the house's wall would cut it along its length and see nothing beyond it.
const shapeA = await onPlan(anna, 1000, 8800);
const shapeB = await onPlan(anna, 6000, 8800);
const sectionsBefore = await anna.locator('g.secmark[data-kind="section"]').evaluateAll((marks) => marks.map((m) => m.dataset.section));
await anna.mouse.click(shapeA.x, shapeA.y);
await anna.mouse.click(shapeB.x, shapeB.y);
await anna.keyboard.press('Escape');
await anna.waitForFunction(
  (before) => [...document.querySelectorAll('g.secmark[data-kind="section"]')].some((m) => !before.includes(m.dataset.section)),
  sectionsBefore,
);
const shapeSection = await anna.evaluate(
  (before) => [...document.querySelectorAll('g.secmark[data-kind="section"]')].find((m) => !before.includes(m.dataset.section)).dataset.section,
  sectionsBefore,
);
const shapeHead = await boxOf(anna.locator(`g.secmark[data-section="${shapeSection}"] [data-section-head]`), "the section's head");
await anna.mouse.dblclick(shapeHead.x + shapeHead.width / 2, shapeHead.y + shapeHead.height / 2);
await anna.waitForFunction((view) => S.view === `sec-${view}`, shapeSection);
pass('Anna draws a section below the Concrete 200 wall, looking at it, and opens it');
if (shapeKernel) {
  const wallLines = `#pv-canvas g.drawn[data-section-view] [data-element="${layeredId}"]`;
  // Attached, not visible: the first of its lines may be upright (a door's jamb), a box of no width,
  // which is never visible.
  await anna.waitForSelector(wallLines, { state: 'attached' });
  // A person presses the wall's own line: the first point along its drawn lines (each line's middle,
  // then a pixel either side of it) where the page shows the wall on top. Its top and base edges lie
  // on Level 2's and Level 1's lines, which a press there may take instead.
  const onWall = await anna.locator(wallLines).evaluateAll((lines, id) => {
    for (const line of lines) {
      const r = line.getBoundingClientRect();
      const [cx, cy] = [r.x + r.width / 2, r.y + r.height / 2];
      const across = r.width >= r.height ? [[0, 0], [0, 1], [0, -1]] : [[0, 0], [1, 0], [-1, 0]];
      for (const [dx, dy] of across) {
        if (document.elementFromPoint(cx + dx, cy + dy)?.closest('[data-element]')?.dataset.element === id) return { x: cx + dx, y: cy + dy };
      }
    }
    return null;
  }, layeredId);
  if (!onWall) throw new Error("FAILED: no point on the wall's drawn lines shows the wall itself");
  await anna.mouse.click(onWall.x, onWall.y);
  const sheet = `#pv-canvas [data-wall-sheet="${layeredId}"]`;
  await anna.waitForSelector(sheet);
  await anna.waitForSelector(`#pv-side [data-wall-constraints="${layeredId}"]`);
  const dimShown = (what) => anna.locator(`${sheet} [data-dim="${what}"] text`).allTextContents();
  const wallLength = await anna.evaluate((w) => {
    const [a, b] = ['start', 'end'].map((name) => window.spare.elements.get(w).el.recipe.args[name].map((t) => Number(String(t).split(':').pop()) / 6400));
    return (Math.round(Math.hypot(b[0] - a[0], b[1] - a[1]) * 10) / 10).toFixed(1);
  }, layeredId);
  check(
    (await anna.locator(`${sheet} [data-wall-shape]`).evaluateAll((arrows) => arrows.map((a) => a.dataset.wallShape).sort().join())) === '0,1,base,top' &&
      JSON.stringify(await dimShown('length')) === JSON.stringify([wallLength]) &&
      (await dimShown('height')).length === 0,
    `a press on its lines chooses it, its Constraints the palette: four arrows, top, base and each end, its length ${wallLength} above it, no height beside it with its top on Level 2`,
  );
  const dragArrow = async (which, [dx, dy]) => {
    // Millimetres on the sheet per screen pixel, from the pane's own drawing as it is now: the sheet
    // can be drawn at another scale after a change (a height shown beside the wall).
    const perPixel = await anna.evaluate(() => 1 / document.querySelector('#pv-canvas svg').getScreenCTM().a);
    const at = await boxOf(anna.locator(`${sheet} [data-wall-shape="${which}"]`), `the ${which} arrow`);
    const [hx, hy] = [at.x + at.width / 2, at.y + at.height / 2];
    await anna.mouse.move(hx, hy);
    await anna.mouse.down();
    for (let i = 1; i <= 10; i += 1) {
      await anna.mouse.move(hx + (dx / perPixel) * (i / 10), hy + (dy / perPixel) * (i / 10));
      await anna.waitForTimeout(16);
    }
    await anna.mouse.up();
  };
  const shapeOf = (page) =>
    page.evaluate((w) => {
      const piece = window.spare.elements.get(w);
      const mmOf = (text) => (text == null ? null : Number(String(text).split(':').pop()) / 6400);
      return {
        height: piece.shape.bounds.max[2] - piece.shape.bounds.min[2],
        offset: mmOf(piece.el.props['@level.offset'] ?? 'q0:0'),
        topOffset: mmOf(piece.el.props['@top.offset'] ?? 'q0:0'),
        top: piece.el.props['@top.level'] ?? null,
        // Each end where it is in the plan: its record's, from where the wall is placed.
        ends: ['start', 'end'].map((name) =>
          piece.el.recipe.args[name].map((text, axis) => mmOf(text) + (axis ? piece.el.placement.y : piece.el.placement.x)),
        ),
      };
    }, layeredId);
  const settled = (cmd) => anna.waitForFunction((c) => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === c, cmd);
  const near = (a, b) => Math.abs(a - b) < 3;
  const first = await shapeOf(anna);
  await dragArrow('top', [0, -300]);
  await settled('wall.levels');
  await anna.waitForFunction(([w, h]) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b && b.max[2] - b.min[2] !== h;
  }, [layeredId, first.height]);
  const raised = await shapeOf(anna);
  check(
    raised.top === '2' && near(raised.topOffset, 300) && raised.height === first.height + raised.topOffset,
    `she drags the top arrow up about 300: its top stays on Level 2, its Top Offset ${raised.topOffset} is what she dragged, and it is that much higher`,
  );
  await dragArrow('base', [0, 200]);
  await settled('wall.levels');
  await anna.waitForFunction((w) => Number(String(window.spare.elements.get(w)?.el.props['@level.offset'] ?? '0').split(':').pop()) !== 0, layeredId);
  await anna.waitForFunction(([w, h]) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b && b.max[2] - b.min[2] !== h;
  }, [layeredId, raised.height]);
  const lowered = await shapeOf(anna);
  check(
    near(lowered.offset, -200) && lowered.top === '2' && lowered.topOffset === raised.topOffset && lowered.height === raised.height - lowered.offset,
    `the base arrow down about 200: its Base Offset ${lowered.offset}, and its top stays where it was`,
  );
  await anna.locator(`#pv-side [data-key="wallcon-top:${layeredId}"]`).selectOption('unconnected');
  await settled('wall.levels');
  await anna.waitForFunction((w) => window.spare.elements.get(w)?.el.props['@top.level'] === undefined, layeredId);
  await anna.waitForSelector(`${sheet} [data-dim="height"]`);
  const freed = await shapeOf(anna);
  check(
    freed.height === lowered.height && JSON.stringify(await dimShown('height')) === JSON.stringify([(Math.round(freed.height * 10) / 10).toFixed(1)]),
    'she makes its top Unconnected in the palette: it keeps its height, and the height shows beside it',
  );
  await dragArrow('top', [0, -100]);
  await settled('wall.levels');
  await anna.waitForFunction(([w, h]) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b && b.max[2] - b.min[2] !== h;
  }, [layeredId, freed.height]);
  const taller = await shapeOf(anna);
  check(
    taller.top === null && near(taller.height - freed.height, 100) && taller.offset === freed.offset,
    `the top arrow now changes its Unconnected Height: ${freed.height} to ${taller.height}, its base as it was`,
  );
  await dragArrow('1', [500, 0]);
  await settled('wall.ends');
  await anna.waitForFunction(([w, e]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.end) !== e, [layeredId, JSON.stringify(await anna.evaluate((w) => window.spare.elements.get(w).el.recipe.args.end, layeredId))]);
  const longer = await shapeOf(anna);
  check(
    near(longer.ends[1][0] - taller.ends[1][0], 500) && longer.ends[1][1] === taller.ends[1][1] && JSON.stringify(longer.ends[0]) === JSON.stringify(taller.ends[0]),
    'the right end arrow about 500 to the right: its line runs on along itself, its other end where it was',
  );
  const before = await recordOn(anna, layeredId);
  await dragArrow('top', [0, longer.height + 300]);
  await anna.waitForSelector(`#pv-side [data-problem="wallcon:${layeredId}"]`);
  check(
    (await anna.locator(`#pv-side [data-problem="wallcon:${layeredId}"]`).textContent()).includes('a top is above its base') &&
      (await recordOn(anna, layeredId)) === before,
    "the top dragged down through its base is refused in the server's words, in its Constraints, and nothing changes",
  );
  for (const page of [ben]) await asBefore(page, layeredId, before);
  pass("Ben's page holds each change Anna made with the arrows");
  for (const cmd of ['wall.ends', 'wall.levels', 'wall.levels', 'wall.levels', 'wall.levels']) await undoOnce(anna, cmd);
  for (const page of [anna, ben]) await asBefore(page, layeredId, shapeWallAsItWas);
  pass('five undos leave the wall as it was, in both browsers');
} else {
  pass('(the stand-in draws no sections: the kernel run drags the arrows)');
}
await anna.click('button.leaf[data-act="view"][data-a="l1"]');
await anna.waitForFunction(() => S.view === 'l1');
// The section goes again, so the sections after this one find the model as they knew it.
const shapeHeadAgain = await boxOf(anna.locator(`g.secmark[data-section="${shapeSection}"] [data-section-head]`), "the section's head");
await anna.mouse.click(shapeHeadAgain.x + shapeHeadAgain.width / 2, shapeHeadAgain.y + shapeHeadAgain.height / 2);
await anna.click(`#pv-side [data-act="stacksecdelete"][data-a="${shapeSection}"]`);
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${shapeSection}"]`, { state: 'detached' });
pass('Anna deletes her section again');
