console.log('\n   A slanted wall');
// Covers: app/tools/architecture/wall-cross-section.js app/tools/architecture/wall-slant-plan.js
//   app/core/plan.js app/core/shapes.js app/core/registry.js app/core/view3d/heights.js
//   app/connect.css crates/construct-api/src/cloud/walls/slant.rs crates/construct-api/src/cloud/walls.rs
//   crates/construct-api/src/cloud/plan_cuts.rs crates/construct-api/src/cloud/stairs.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/levels.rs
//   crates/construct-regen/src/kernel/layered.rs crates/construct-regen/src/stand_in.rs
//   crates/construct-model/src/geometry.rs crates/construct-dimensions/src/trig.rs
//   crates/construct-walls/src/joins/sections.rs crates/construct-regen/src/joins.rs
//   crates/construct-regen/src/kernel/layered/slanted.rs server/src/http.rs server/src/service.rs
// The other program's slanted wall (read in its 2027, 12 Dec 2026; construct-standard 02-walls):
// the chosen Concrete 200 wall's properties have their own group, Cross-Section Definition, right
// after Constraints: Cross-Section, Vertical. It holds a door, and a slanted wall with doors in it is
// a later piece (A255): made Slanted, it is refused in words under the rows. Anna draws a Concrete
// 200 wall of her own, 3 m long, 2700 high, joined to nothing, and makes it Slanted: Angle From
// Vertical shows, 0.0°. She types 10: in both browsers each layer's top is moved its height times
// tan 10 across from its base, and the plan draws the wall where the plan's cut plane crosses it,
// moved the cut's height above the wall's base times tan 10 across, with what lies below the cut
// outside it in projection lines. -10 moves it the other way. 90 is refused in the other program's
// words, under the rows, and nothing changes. Vertical takes the angle away and the projection lines
// with it. Five undos take her wall away and leave the door's wall as it was, in both browsers.
let swlWall = layeredId;
const swlRows = () => `#pv-side [data-wall-cross-section="${swlWall}"]`;
const swlAsItWas = await recordOn(anna, layeredId);
const swlSelect = anna.locator('#pv-side select[data-chg="wallcross"]');
const swlAngle = anna.locator('#pv-side input[data-chg="wallslant"]');
const swlTan = Math.tan((10 * Math.PI) / 180);
// Waits until `page` holds the wall's slant as `want` with nothing of its own on its way; saying
// what it holds, and any refusal under the rows, if it does not come.
const swlSlantIs = async (page, want) => {
  const read = () =>
    page.evaluate(
      (w) => ({
        pending: window.spare.pending.length,
        slant: window.spare.elements.get(w)?.el.recipe.args.slant ?? null,
        refused: document.querySelector(`#pv-side [data-problem="wallcross:${w}"]`)?.textContent ?? null,
      }),
      swlWall,
    );
  for (let tries = 0; tries < 300; tries += 1) {
    const got = await read();
    if (got.pending === 0 && got.slant === want) return;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${page === anna ? 'Anna' : 'Ben'}'s page holds ${JSON.stringify(await read())}, not the slant ${want}`);
};
// How far each layer's top is from its base, and how high the wall is, in what the page built.
const swlMoves = (page) =>
  page.evaluate((w) => {
    const shape = window.spare.elements.get(w)?.shape;
    const parts = shape?.displays?.[0]?.parts ?? [];
    return {
      height: shape ? shape.bounds.max[2] - shape.bounds.min[2] : null,
      moves: parts.map((p) => (p.top?.length ? Math.hypot(p.top[0][0] - p.outline[0][0], p.top[0][1] - p.outline[0][1]) : 0)),
    };
  }, swlWall);
// Where the plan draws the wall's first layer, from its outline as built: [across x, across y].
const swlDrawn = (page) =>
  page.evaluate((w) => {
    const piece = window.spare.elements.get(w);
    const group = document.querySelector(`#pv-canvas g.element[data-id="${w}"]`);
    const poly = group?.querySelector('polygon.part');
    if (!piece?.shape || !poly) return null;
    const [x, y] = poly.getAttribute('points').split(' ')[0].split(',').map(Number);
    const [ox, oy] = piece.shape.displays[0].parts[0].outline[0];
    return [x - Number(group.dataset.x) - ox, y - Number(group.dataset.y) - oy];
  }, swlWall);
const swlBeyond = (page) => page.locator(`#pv-canvas g.element[data-id="${swlWall}"] polygon.beyond`).count();
const swlMm = (stored) => Number(String(stored).split(':').pop()) / 6400;
// Chooses a wall joined to nothing by a click on its middle, as pickWall does for one with joints.
const swlPick = async (page, id) => {
  const at = await box(page, id);
  const middle = [at.x + at.width / 2, at.y + at.height / 2];
  const onIt = await page.evaluate(([w, [x, y]]) => document.elementFromPoint(x, y)?.closest('[data-id]')?.dataset.id === w, [id, middle]);
  if (!onIt) throw new Error(`FAILED: the middle of ${id} does not show the wall itself`);
  await page.mouse.click(middle[0], middle[1]);
  await page.waitForFunction((w) => S.sel === w, id);
};

// Back from the Workshop to the plan, where the wall is, in both browsers.
for (const page of [anna, ben]) {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector(`#pv-canvas g.element[data-id="${layeredId}"]`);
}
await anna.keyboard.press('Escape');
await pickWall(anna, layeredId);
await anna.waitForSelector(swlRows());
await anna.waitForSelector(`#pv-side [data-wall-constraints="${layeredId}"]`);
const swlGroup = {
  rows: await anna.$$eval(`${swlRows()} th`, (cells) => cells.map((cell) => cell.textContent)),
  chosen: await swlSelect.inputValue(),
  label: await anna.locator(swlRows()).evaluate((t) => t.previousElementSibling?.textContent ?? null),
  afterConstraints: await anna.locator(swlRows()).evaluate((t) => {
    const constraints = document.querySelector(`#pv-side [data-wall-constraints="${t.dataset.wallCrossSection}"]`);
    return constraints ? Boolean(constraints.compareDocumentPosition(t) & Node.DOCUMENT_POSITION_FOLLOWING) : null;
  }),
};
check(
  JSON.stringify(swlGroup) ===
    JSON.stringify({ rows: ['Cross-Section'], chosen: 'vertical', label: 'Cross-Section Definition', afterConstraints: true }),
  `its own group, Cross-Section Definition, after Constraints: Cross-Section, Vertical (${JSON.stringify(swlGroup)})`,
);
const swlDoorName = JSON.parse(swlAsItWas).name;
await swlSelect.selectOption('slanted');
await anna.waitForSelector(`#pv-side [data-problem="wallcross:${layeredId}"]`);
check(
  (await anna.locator(`#pv-side [data-problem="wallcross:${layeredId}"]`).textContent()) ===
    `${swlDoorName} cannot be slanted yet while it has doors, windows or openings in it (job 28.32, piece A255).` &&
    (await anna.evaluate((w) => window.spare.elements.get(w).el.recipe.args.slant ?? null, layeredId)) === null,
  'the wall with a door in it is refused Slanted, in words under the rows naming the piece that builds it',
);

// Her own wall, joined to nothing.
await anna.keyboard.press('Escape');
swlWall = 'W-slant';
await anna.evaluate(
  (args) => window.spare.edit('wall.draw', args),
  { element: swlWall, type: 'wall-concrete-200', level: '1', start: ['1000', '8700'], end: ['4000', '8700'], height: '2700 mm' },
);
for (const page of [anna, ben]) {
  await page.waitForFunction((w) => window.spare.pending.length === 0 && Boolean(window.spare.elements.get(w)?.shape), swlWall);
}
// How high the open plan's cut plane is above her wall's base, from the server's own answers.
const swlRecord = JSON.parse(await recordOn(anna, swlWall));
const swlCuts = await asAnna('plan-cuts');
const swlLevels = await asAnna('levels');
const swlOpen = await anna.evaluate(() => window.spare.openView);
const swlPlan = swlCuts.find((p) => p.view === swlOpen) ?? swlCuts.find((p) => p.level === swlRecord.props['@level']);
check(Boolean(swlPlan), "the server answers the open plan's cut plane");
const swlBase =
  swlMm(swlLevels.find((level) => level.id === swlRecord.props['@level']).elevation) +
  (swlRecord.props['@level.offset'] === undefined ? 0 : swlMm(swlRecord.props['@level.offset']));
const swlAbove = swlMm(swlPlan.cut.value) - swlBase;

await swlPick(anna, swlWall);
await anna.waitForSelector(swlRows());
await swlSelect.selectOption('slanted');
for (const page of [anna, ben]) await swlSlantIs(page, 'angle:0');
await anna.waitForSelector(`${swlRows()} input[data-chg="wallslant"]`);
check(
  (await swlAngle.inputValue()) === '0.0°' && (await swlMoves(anna)).moves.every((m) => m === 0) && (await swlBeyond(anna)) === 0,
  'made Slanted, Angle From Vertical shows 0.0° and the wall stands as it did',
);

await swlAngle.fill('10');
await swlAngle.press('Tab');
for (const page of [anna, ben]) await swlSlantIs(page, 'angle:90000000');
for (const page of [anna, ben]) {
  const { height, moves } = await swlMoves(page);
  check(
    moves.length > 0 && moves.every((m) => Math.abs(m - height * swlTan) <= 1.5),
    `10: each layer's top is its height times tan 10 (${(height * swlTan).toFixed(1)} mm) across from its base: ${moves.join(', ')}`,
  );
}
const swlHeight = (await swlMoves(anna)).height;
const swlWant = Math.min(Math.max(swlAbove, 0), swlHeight) * swlTan;
await anna.waitForFunction((w) => document.querySelector(`#pv-canvas g.element[data-id="${w}"] polygon.beyond`), swlWall);
const swlUp = await swlDrawn(anna);
check(
  Math.abs(Math.hypot(...swlUp) - swlWant) <= 1.5 && (await swlBeyond(anna)) === 1,
  `the plan draws it where its cut plane, ${swlAbove} mm above its base, crosses it: ${Math.hypot(...swlUp).toFixed(1)} mm across, ${swlWant.toFixed(1)} wanted, with projection lines below the cut`,
);

// Another wall drawn from its end joins it, and it stays slanted (piece A254: the other program
// keeps slanted walls joined, each cut by the other's faces where they stand at each height).
await anna.evaluate(
  (args) => window.spare.edit('wall.draw', args),
  { element: 'W-slant-b', type: 'wall-concrete-200', level: '1', start: ['4000', '8700'], end: ['4000', '6200'], height: '2700 mm' },
);
for (const page of [anna, ben]) {
  await page.waitForFunction(() => window.spare.pending.length === 0 && Boolean(window.spare.elements.get('W-slant-b')?.shape));
}
check(
  (await anna.evaluate((w) => window.spare.elements.get(w).el.recipe.args.slant, swlWall)) === 'angle:90000000',
  'a wall drawn from its end joins it, and it stays slanted',
);
if (process.env.STACK_GEOMETRY === 'kernel') {
  // The upright wall's end at the joint runs on with the slanted wall's faces: at its top each
  // corner there is the lean (its height times tan 10) along it from its base, the rest unmoved.
  const swlJoined = await anna.evaluate(() => {
    const display = window.spare.elements.get('W-slant-b').shape.displays[0];
    return {
      corners: display.outline.length,
      tops: display.top?.length ?? 0,
      moves: display.outline.map(([x, y], i) => Math.round(Math.hypot(display.top[i][0] - x, display.top[i][1] - y) * 10) / 10),
    };
  });
  const swlLean = swlHeight * swlTan;
  check(
    swlJoined.tops === swlJoined.corners &&
      swlJoined.moves.filter((m) => Math.abs(m - swlLean) <= 1.5).length === 2 &&
      swlJoined.moves.every((m) => m === 0 || Math.abs(m - swlLean) <= 1.5),
    `the upright wall's two corners at the joint move ${swlLean.toFixed(1)} mm up its height with the slanted wall's faces, the rest stay: ${swlJoined.moves.join(', ')}`,
  );
  await anna.waitForSelector('#pv-canvas g.element[data-id="W-slant-b"] polygon.beyond');
  pass('the plan draws the upright wall where the cut plane crosses it, with projection lines below the cut');
}
await undoOnce(anna, 'wall.draw');
for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('W-slant-b'));
await swlPick(anna, swlWall);
await anna.waitForSelector(`${swlRows()} input[data-chg="wallslant"]`);

await swlAngle.fill('-10');
await swlAngle.press('Tab');
for (const page of [anna, ben]) await swlSlantIs(page, 'angle:-90000000');
const swlDown = await until(
  () => swlDrawn(anna),
  (drawn) => Boolean(drawn) && drawn[0] * swlUp[0] + drawn[1] * swlUp[1] < 0,
  'the plan draws it the other way',
);
check(Math.abs(Math.hypot(...swlDown) - swlWant) <= 1.5, '-10 draws it as far across the other way');

await swlAngle.fill('90');
await swlAngle.press('Tab');
await anna.waitForSelector(`#pv-side [data-problem="wallcross:${swlWall}"]`);
check(
  (await anna.locator(`#pv-side [data-problem="wallcross:${swlWall}"]`).textContent()) === 'Please enter a value between -90.0° and 90.0°.' &&
    (await anna.evaluate((w) => window.spare.elements.get(w).el.recipe.args.slant, swlWall)) === 'angle:-90000000',
  "90 is refused in the other program's words, under the rows, and nothing changes",
);

await swlSelect.selectOption('vertical');
for (const page of [anna, ben]) await swlSlantIs(page, null);
await anna.waitForFunction((w) => !document.querySelector(`#pv-canvas g.element[data-id="${w}"] polygon.beyond`), swlWall);
check((await swlAngle.count()) === 0, 'Vertical takes Angle From Vertical away, and the projection lines');

for (let i = 0; i < 4; i += 1) await undoOnce(anna, 'wall.slant');
await undoOnce(anna, 'wall.draw');
for (const page of [anna, ben]) {
  await page.waitForFunction((w) => !window.spare.elements.has(w), swlWall);
  await asBefore(page, layeredId, swlAsItWas);
}
pass("five undos take her wall away and leave the door's wall as it was, in both browsers");
