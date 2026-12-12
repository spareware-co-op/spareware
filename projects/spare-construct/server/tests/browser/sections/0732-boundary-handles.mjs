console.log('\n   Boundary handles');
// Covers: app/tools/modify/boundary-grips.js app/tools/modify/grips-slabs.js
//   app/tools/modify/grips-voids.js app/core/registry.js app/core/plan.js app/tools/index.js
//   app/tools/architecture/floor.js app/tools/architecture/slab-shape.js
// A floor made in the middle of the plan, and an opening in it. Anna picks the floor: a dot at each
// corner and a bar on each edge. She drags a corner a metre on: the corner moves in both browsers,
// each edge keeping its ID, and her undo takes it back. She drags an edge half a metre square to
// itself: both of its corners go with it; undone. A corner dragged so the boundary would cross
// itself is refused in the server's words, beside the floor's properties and in the toast, and
// writes nothing. She picks the opening and drags one of its corners: its outline follows, in both
// browsers; undone. Then she lets go. Ben touches none of it.
await anna.evaluate(() => ACT.seltool());
await anna.keyboard.press('Escape');
// The middle of what the plan shows, in model millimetres, on the snap.
const bhMiddle = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const shown = document.querySelector('#pv-canvas').getBoundingClientRect();
  const point = svg.createSVGPoint();
  point.x = shown.x + shown.width / 2;
  point.y = shown.y + shown.height / 2;
  const at = point.matrixTransform(svg.getScreenCTM().inverse());
  return [Math.round(at.x / 1000) * 1000, Math.round(at.y / 1000) * 1000];
});
const [bhX, bhY] = bhMiddle;
const bhFloor = 'F-bh';
const bhOpening = 'O-bh';
await anna.evaluate(([x, y, id]) => {
  const at = (key, px, py) => ({ id: key, at: [`${px}`, `${py}`] });
  const corners = [at('b0', x - 2000, y - 1500), at('b1', x + 2000, y - 1500), at('b2', x + 2000, y + 1500), at('b3', x - 2000, y + 1500)];
  window.spare.edit('floor.create', { element: id, type: 'floor-concrete-200', level: window.spare.level, boundary: { outer: corners } });
}, [bhX, bhY, bhFloor]);
await anna.waitForFunction((id) => window.spare.pending.length === 0 && window.spare.elements.has(id), bhFloor);
await ben.waitForFunction((id) => window.spare.elements.has(id), bhFloor);
// A floor's outer corners in model steps, each with the ID of the edge from it, as its record holds them.
const bhCorners = (page, id) =>
  page.evaluate((w) => {
    const stored = window.spare.elements.get(w)?.el.recipe.args.boundary;
    const sketch = stored?.sketch;
    return JSON.stringify((stored?.outer ?? []).map((edge) => {
      const point = sketch.points[sketch.lines[edge.line].start];
      return [edge.id, point.x, point.y];
    }));
  }, id);
const bhHolds = (page, id, want) =>
  page
    .waitForFunction(([w, text]) => {
      const stored = window.spare.elements.get(w)?.el.recipe.args.boundary;
      const sketch = stored?.sketch;
      if (!sketch) return false;
      const now = (stored.outer ?? []).map((edge) => {
        const point = sketch.points[sketch.lines[edge.line].start];
        return [edge.id, point.x, point.y];
      });
      return JSON.stringify(now) === text;
    }, [id, want])
    .catch(async (error) => {
      // What the element holds instead, in millimetres (diagnostics only).
      const mm = (text) => JSON.parse(text).map(([edge, x, y]) => [edge, x / 6400, y / 6400]);
      const now = await bhCorners(page, id).catch(() => '[]');
      throw new Error(`FAILED: ${id} holds the corners wanted (${error.message.split(String.fromCharCode(10))[0]}; wanted ${JSON.stringify(mm(want))}, holds ${JSON.stringify(mm(now))})`);
    });
const bhSteps = (mm) => mm * 6400;
const bhGrips = (id) => `#pv-canvas g.bound-grips[data-grips="${id}"]`;
// A click on the first of `points` (model millimetres) where the element `id` is what is drawn on top.
const bhPick = async (page, id, points) => {
  for (const [x, y] of points) {
    const [sx, sy] = await onScreen(page, x, y);
    const top = await page.evaluate(([px, py]) => document.elementFromPoint(px, py)?.closest('[data-id]')?.dataset.id ?? null, [sx, sy]);
    if (top === id) {
      await page.mouse.click(sx, sy);
      await page.waitForSelector(`${bhGrips(id)} [data-corner="0"]`);
      return;
    }
  }
  throw new Error(`${id} is under something else at every point tried`);
};
// A handle dragged by the pointer to a point of the model, in ten steps.
const bhDrag = async (page, handle, what, [x, y]) => {
  const at = await boxOf(page.locator(handle), what);
  const [hx, hy] = [at.x + at.width / 2, at.y + at.height / 2];
  const [tx, ty] = await onScreen(page, x, y);
  await page.mouse.move(hx, hy);
  await page.mouse.down();
  for (let i = 1; i <= 10; i += 1) {
    await page.mouse.move(hx + ((tx - hx) * i) / 10, hy + ((ty - hy) * i) / 10);
    await page.waitForTimeout(16);
  }
  await page.mouse.up();
};
const bhInside = [[bhX - 1200, bhY - 900], [bhX + 1200, bhY + 900], [bhX - 1200, bhY + 900], [bhX + 1200, bhY - 900], [bhX, bhY + 1200]];
const bhBefore = await bhCorners(anna, bhFloor);
const bhRecord = await recordOn(anna, bhFloor);
await bhPick(anna, bhFloor, bhInside);
// Anna's plan zoomed in about the floor, to 15 mm a pixel or nearer: a handle dragged lands where the
// snaps put it, and on the plan fitted to the level their reach of ten pixels takes in what is drawn
// hundreds of millimetres off. At 15 mm a pixel everything dragged to, 3 m round the floor's middle,
// is still on the plan. It is zoomed to fit again at the end of the section.
await anna.evaluate(() => document.activeElement?.blur());
const bhPixel = () => anna.evaluate(() => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a));
{
  const [cx, cy] = await onScreen(anna, bhX, bhY);
  await anna.mouse.move(cx, cy);
  for (let notches = 0; notches < 40 && (await bhPixel()) > 15; notches += 1) {
    const was = await bhPixel();
    await anna.mouse.wheel(0, -100);
    await anna.waitForFunction((before) => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a) < before, was);
  }
  await anna.waitForSelector(`${bhGrips(bhFloor)} [data-corner="0"]`);
}
check(
  (await anna.locator(`${bhGrips(bhFloor)} [data-corner]`).count()) === 4 && (await anna.locator(`${bhGrips(bhFloor)} [data-edge]`).count()) === 4,
  'Anna picks the floor: a dot at each corner, and a bar on each edge',
);
check(
  ((await anna.locator('#pv-side [data-bound-grips-help]').textContent()) ?? '').includes('corner dot'),
  "the floor's properties say what the dots and bars do",
);

const bhMoved = (moves) => {
  const corners = JSON.parse(bhBefore);
  for (const [k, dx, dy] of moves) corners[k] = [corners[k][0], corners[k][1] + bhSteps(dx), corners[k][2] + bhSteps(dy)];
  return JSON.stringify(corners);
};
await bhDrag(anna, `${bhGrips(bhFloor)} [data-corner="2"]`, "the floor's third corner", [bhX + 3000, bhY + 1500]);
const bhCornerMoved = bhMoved([[2, 1000, 0]]);
for (const page of [anna, ben]) await bhHolds(page, bhFloor, bhCornerMoved);
pass('Anna drags a corner a metre on, and in both browsers that corner moves and every edge keeps its ID');
// The drag was the handle's, not a selection box: the floor alone is still chosen, its handles shown.
await anna.waitForSelector(`${bhGrips(bhFloor)} [data-corner="0"]`);
check(
  (await anna.locator('#pv-canvas .sel-many').count()) === 0 && (await anna.locator('#pv-canvas .sel-box').count()) === 0,
  'the drag chose nothing else: the floor alone stays chosen, with its handles',
);
await shot(anna, 'anna-floor-corner-dragged');
// Ben opens the 3D view by the project browser: it holds the floor his page built from the dragged
// boundary. Then he goes back to the plan he had open: a level's plan or a model view, whichever
// the project browser marks.
const bhOpenLeaf = '#browser :is([data-act="view"], [data-act="stackview"])[aria-current="true"]';
const [bhPlanAct, bhPlan] = await ben.evaluate((sel) => {
  const leaf = document.querySelector(sel);
  return [leaf?.dataset.act ?? null, leaf?.dataset.a ?? null];
}, bhOpenLeaf);
check(bhPlan !== null, `Ben's project browser marks the plan he has open (${bhPlanAct} ${bhPlan})`);
await ben.click('#browser [data-act="go"][data-a="3d"]');
await ben.waitForSelector('#iso-canvas canvas');
await ben.waitForFunction((id) => {
  const store = window.spare.three?.store;
  return store?.has(id) === true && store.slots(id).length > 0;
}, bhFloor);
await bhHolds(ben, bhFloor, bhCornerMoved);
await shot(ben, 'ben-floor-corner-dragged-3d');
pass('Ben opens the 3D view, and it holds the floor as Anna dragged it');
await ben.click(`#browser [data-act="${bhPlanAct}"][data-a="${bhPlan}"]`);
await ben.waitForSelector(`#browser [data-act="${bhPlanAct}"][data-a="${bhPlan}"][aria-current="true"]`);
await ben.waitForSelector('#pv-canvas svg');
await ben.waitForFunction((id) => window.spare.pending.length === 0 && window.spare.elements.has(id), bhFloor);
await undoOnce(anna, 'floor.boundary');
for (const page of [anna, ben]) await asBefore(page, bhFloor, bhRecord);
pass('her undo takes the drag back, in both browsers');

await anna.waitForSelector(`${bhGrips(bhFloor)} [data-edge="0"]`);
await bhDrag(anna, `${bhGrips(bhFloor)} [data-edge="0"]`, "the floor's first edge", [bhX, bhY - 1000]);
const bhEdgeMoved = bhMoved([[0, 0, 500], [1, 0, 500]]);
for (const page of [anna, ben]) await bhHolds(page, bhFloor, bhEdgeMoved);
pass('she drags an edge half a metre square to itself, and both of its corners go with it, in both browsers');
await undoOnce(anna, 'floor.boundary');
for (const page of [anna, ben]) await asBefore(page, bhFloor, bhRecord);
pass('and her undo takes that back');

await anna.waitForSelector(`${bhGrips(bhFloor)} [data-corner="1"]`);
await bhDrag(anna, `${bhGrips(bhFloor)} [data-corner="1"]`, "the floor's second corner", [bhX, bhY + 3000]);
const bhRefusal = `#pv-side [data-problem="grips:${bhFloor}"]`;
await anna.waitForSelector(bhRefusal);
const bhWords = await anna.locator(bhRefusal).textContent();
check(
  bhWords.length > 0 && bhWords === (await anna.locator('#toast-m').textContent()) && (await recordOn(ben, bhFloor)) === bhRecord,
  `a corner dragged so the boundary would cross itself is refused in the server's words, beside the floor's properties and in the toast, and writes nothing (${bhWords})`,
);

// An opening in the floor: its outline's corners are handles too.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), bhFloor);
await anna.evaluate(([x, y, host, id]) => {
  const corner = (px, py) => [`${px} mm`, `${py} mm`];
  const outline = [corner(x - 500, y - 500), corner(x + 500, y - 500), corner(x + 500, y + 500), corner(x - 500, y + 500)];
  window.spare.edit('opening.draw', { element: id, host, outline });
}, [bhX, bhY, bhFloor, bhOpening]);
await anna.waitForFunction((id) => window.spare.pending.length === 0 && window.spare.elements.has(id), bhOpening);
await ben.waitForFunction((id) => window.spare.elements.has(id), bhOpening);
const bhOutline = (page, id) => page.evaluate((w) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.outline ?? null), id);
const bhOpeningBefore = await recordOn(anna, bhOpening);
const bhOutlineWas = JSON.parse(await bhOutline(anna, bhOpening));
await bhPick(anna, bhOpening, [[bhX + 450, bhY], [bhX - 450, bhY], [bhX, bhY + 450], [bhX, bhY - 450]]);
check((await anna.locator(`${bhGrips(bhOpening)} [data-corner]`).count()) === 4, 'Anna picks the opening: a dot at each corner of its outline');
// Its third corner as stored (steps, in the plan: an opening's placement is the origin), 200 mm on.
const [bhOx, bhOy] = bhOutlineWas[2].map((steps) => steps / 6400);
await bhDrag(anna, `${bhGrips(bhOpening)} [data-corner="2"]`, "the opening's third corner", [bhOx + 200, bhOy]);
const bhOutlineMoved = JSON.stringify(bhOutlineWas.map(([x, y], k) => (k === 2 ? [x + bhSteps(200), y] : [x, y])));
for (const page of [anna, ben]) await page.waitForFunction(([w, text]) => JSON.stringify(window.spare.elements.get(w)?.el.recipe.args.outline ?? null) === text, [bhOpening, bhOutlineMoved]);
pass("she drags one of its corners 200 mm on, and its outline follows, in both browsers");
await undoOnce(anna, 'opening.outline');
for (const page of [anna, ben]) await asBefore(page, bhOpening, bhOpeningBefore);
pass('and her undo takes it back');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through the boundary handles' edits matches the server's`);
}
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), bhOpening);
pass('Anna lets go of the opening, and Ben sees it free');
// Anna's plan zoomed to fit again, as it was before the handles.
await anna.click('.rb-nav [data-act="zoom"][data-a="fit"]');
await anna.evaluate(() => document.activeElement?.blur());
