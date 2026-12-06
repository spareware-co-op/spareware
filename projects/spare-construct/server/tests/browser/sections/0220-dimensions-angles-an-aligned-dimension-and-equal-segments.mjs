console.log('\n   Dimensions: angles, an aligned dimension and equal segments');
// Covers: app/tools/architecture/dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/architecture/grid.js crates/construct-grids/ crates/construct-api/src/cloud/grids.rs
//   crates/construct-regen/src/datum.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Both people have Level 1's working plan open. Anna draws grid lines south of the building, above the view bar (the
// wall tool draws along x or y; a grid goes any way): one running east, one at 3:4 off it, one
// square to that (a 3:4:5 corner, off the axes) and one parallel to the 3:4 grid, 500 mm across
// it. With the dimension tool she measures the angle between the first two (36.87°, the nearest
// unit, not exact) and the corner (90.00°, exact), each by picking the two grids and clicking
// inside the angle she means, and the aligned distance across the parallel pair (500 mm). Ben's
// browser draws each as the server worked it out, and Ben reads the angle in his palette. Then she
// draws four walls across a run and dimensions them as a string; Ben is working on one of them when
// she makes the segments equal, and the server says so by name; once he lets go she makes them
// equal, the walls move in one step and both browsers show three equal segments; her undo puts
// every wall back. Each thing is drawn after the last one is there, as a person draws.
for (const page of [anna, ben]) {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await page.click(viewLeaf('Level 1 working plan'));
}
await anna.waitForSelector('#pv-canvas svg');
await ben.waitForSelector('#pv-canvas svg');
// A click on the plan where a person would click: once nothing covers that spot (a note, a
// toast, the edge of the window), and if something does, it is said what.
const clickPlan = async (page, x, y) => {
  const [sx, sy] = await onScreen(page, x, y);
  await page
    .waitForFunction(([px, py]) => document.elementFromPoint(px, py)?.closest('#pv-canvas svg'), [sx, sy])
    .catch(async (error) => {
      const over = await page.evaluate(([px, py]) => {
        const e = document.elementFromPoint(px, py);
        return e ? `${e.tagName} ${e.id} ${e.getAttribute('class')} ${e.textContent?.slice(0, 80)}` : `nothing (the window is ${innerWidth} by ${innerHeight})`;
      }, [sx, sy]);
      console.log(`   (${x}, ${y}) in ${page === anna ? 'Anna' : 'Ben'}'s plan, at ${Math.round(sx)}, ${Math.round(sy)} on screen, is under ${over}`);
      throw error;
    });
  await page.mouse.click(sx, sy);
};
const angText = (id) => `#pv-canvas g.dim[data-dim="${id}"] text.dimt[data-segment]`;
const ownGridIds = (page) => page.locator(ownGrids).evaluateAll((gs) => gs.map((g) => g.dataset.datum));
// Anna makes a grid from one point to another, through the page's own edit path; both browsers have
// it before she makes the next. The angles and the distance measured below hold only for lines
// exactly 3:4, square and parallel, and a free click lands where the pointer is, to a part of a
// pixel (no rounding on the page, piece A157), so these grids are made at exact points; drawing a
// grid by its two clicks is the section "Grids on the page".
const angGrid = async (from, to) => {
  const before = await ownGridIds(anna);
  await anna.evaluate(
    ([[x0, y0], [x1, y1]]) =>
      window.spare.edit('grid.create', { grid: `G-${crypto.randomUUID().slice(0, 8)}`, name: null, x0: `${x0} mm`, y0: `${y0} mm`, x1: `${x1} mm`, y1: `${y1} mm` }),
    [from, to],
  );
  for (const page of [anna, ben]) {
    await page
      .waitForFunction(
        ([at, seen]) => [...document.querySelectorAll(at)].some((g) => !seen.includes(g.dataset.datum)),
        [ownGrids, before],
      )
      .catch(async (error) => {
        // Say what the page had in hand, so a miss is read to its cause.
        const state = await page.evaluate(() => ({
          hint: document.querySelector('#hint')?.textContent,
          problems: [...window.spare.problems.entries()],
          pending: window.spare.pending.length,
          view: window.spare.openView,
        }));
        console.log(`   the grid from ${from} to ${to} is not drawn in ${page === anna ? 'Anna' : 'Ben'}'s browser: ${JSON.stringify(state)}`);
        throw error;
      });
  }
  await anna.keyboard.press('Escape');
  return (await ownGridIds(anna)).find((id) => !before.includes(id));
};
// East; 3:4 off it; square to that; parallel to the 3:4 grid, 500 mm across.
const angGrids = [];
for (const [from, to] of [
  [[7000, 8500], [9400, 8500]],
  [[7400, 8800], [8600, 9700]],
  [[9600, 8800], [9000, 9600]],
  [[7100, 9200], [8300, 10100]],
]) {
  angGrids.push(await angGrid(from, to));
}
check(
  (await anna.locator(gridGroup(angGrids[1])).getAttribute('data-x1')) === '8600' &&
    (await ben.locator(gridGroup(angGrids[3])).getAttribute('data-y1')) === '10100',
  'Anna makes four grids, one east, one at 3:4, one square to it and one parallel to it, and both browsers have them where she made them',
);
// Anna draws walls, one at a time: each is there before she draws the next.
const newLayered = (before) =>
  [...window.spare.elements.values()]
    .filter((p) => p.el.recipe.op === 'wall.layered' && !before.includes(p.el.id) && p.fill?.recipe?.args?.layers)
    .map((p) => [p.el.id, p.el.recipe.args.start.map((v) => Number(v.split(':').pop()) / 6400)]);
const drawWalls = async (page, walls) => {
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await page.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
  const before = await wallsOf(page);
  // The snap each wall's first click took, as the page marks it before the click (null with none).
  const snaps = [];
  for (const [n, [x0, y0, x1, y1]] of walls.entries()) {
    await page.waitForSelector('#pv-canvas svg');
    const [sx, sy] = await onScreen(page, x0, y0);
    await page.mouse.move(sx, sy, { steps: 3 });
    await page.waitForTimeout(50);
    snaps.push(await page.evaluate(() => document.querySelector('#pv-canvas g.snap-mark')?.dataset.at ?? null));
    await clickPlan(page, x0, y0);
    await page.waitForFunction(() => document.querySelector('#hint')?.textContent.includes('end point'));
    await clickPlan(page, x1, y1);
    await page.waitForFunction(
      ([seen, count]) => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered' && !seen.includes(p.el.id)).length === count,
      [before, n + 1],
    );
  }
  await page.keyboard.press('Escape');
  return snaps;
};
const bothHave = async (before, count) => {
  for (const page of [anna, ben]) {
    await page.waitForFunction(
      ([seen, n]) => [...window.spare.elements.values()].filter((p) => p.el.recipe.op === 'wall.layered' && !seen.includes(p.el.id) && p.fill?.recipe?.args?.layers).length === n,
      [before, count],
    );
  }
};

// The tool offers every kind; an angle is two grids and a click inside the angle meant.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:dim"]').click();
const kindSelect = '#pv-side select[data-key="dim-layout"]';
await anna.waitForSelector(kindSelect);
const kinds = await anna.locator(`${kindSelect} option`).evaluateAll((options) => options.map((o) => o.value));
check(
  ['horizontal', 'vertical', 'aligned', 'ordinate-x', 'ordinate-y', 'angular', 'radial', 'diameter', 'arc_length'].every((k) => kinds.includes(k)),
  'the dimension tool offers linear, aligned, ordinate, angle, radius, diameter and arc length dimensions',
);
const makeDimension = async (kind, picks, place) => {
  await anna.locator(kindSelect).selectOption(kind);
  await anna.waitForFunction(([at, k]) => document.querySelector(at)?.value === k, [kindSelect, kind]);
  for (const [i, [x, y]] of picks.entries()) {
    await clickPlan(anna, x, y);
    await anna.waitForSelector(`#pv-canvas g.dim-pick[data-pick="${i}"]`);
  }
  const before = (await dimListing()).map((d) => d.id);
  await clickPlan(anna, place[0], place[1]);
  await anna.waitForFunction(
    ([at, seen]) => [...document.querySelectorAll(at)].some((g) => !seen.includes(g.dataset.dim)),
    ['#pv-canvas g.dim[data-kind="dimension"]', before],
  );
  const made = (await dimListing()).find((d) => !before.includes(d.id));
  return made;
};
const acute = await makeDimension('angular', [[8200, 8500], [8000, 9250]], [8000, 8750]);
check(acute.kind === 'angular' && acute.figure.kind === 'arc', 'Anna picks the east grid and the 3:4 grid and clicks inside the angle: the server makes an angle drawn as an arc');
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(acute.id), '36.87°']);
}
check(
  acute.segments[0].angle === 'angle:331829079' && acute.segments[0].exact === false,
  'both browsers show 36.87°: the nearest unit to 36.8699°, marked not exact',
);
check((await ben.locator(`#pv-canvas g.dim[data-dim="${acute.id}"] path.dim-arc`).count()) === 1, "and Ben's browser draws its arc");
const corner = await makeDimension('angular', [[8000, 9250], [9300, 9200]], [8500, 9400]);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(corner.id), '90.00°']);
}
check(corner.segments[0].exact === true, 'the 3:4:5 corner off the axes is exactly 90.00° in both browsers');
const across = await makeDimension('aligned', [[8000, 9250], [7700, 9650]], [7850, 9450]);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [angText(across.id), '500 mm']);
}
check(across.layout.kind === 'aligned' && across.segments[0].exact, 'an aligned dimension across the parallel grids reads 500 mm, exactly, in both browsers');
await shot(anna, 'anna-angles');
await shot(ben, 'ben-angles');

// Ben picks the angle: his palette reads it as the server words it.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const [arcX, arcY] = await ben.evaluate((id) => {
  const d = window.spare.dimensions.list.find((x) => x.id === id);
  return [Number(d.figure.middle.x.split(':').pop()) / 6400, Number(d.figure.middle.y.split(':').pop()) / 6400];
}, acute.id);
await clickPlan(ben, arcX, arcY);
await ben.waitForSelector(`#pv-canvas g.dim[data-dim="${acute.id}"][data-picked="yes"]`);
check((await ben.locator('#pv-side [data-dim-kind]').textContent()) === 'Angle', "Ben picks the angle by its arc and his palette says it is an angle");
check((await ben.locator('#pv-side [data-dim-segment="0"]').textContent()) === '36.87°', 'with its value');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A string across four walls, made equal.
await anna.keyboard.press('Escape');
const eqWallsBefore = await wallsOf(anna);
const eqSnaps = await drawWalls(anna, [
  [11000, 8500, 11000, 9700],
  [11600, 8500, 11600, 9700],
  [13500, 8500, 13500, 9700],
  [14000, 8500, 14000, 9700],
]);
await bothHave(eqWallsBefore, 4);
const eqDrawn = (await anna.evaluate(newLayered, eqWallsBefore)).sort((a, b) => a[1][0] - b[1][0]);
const eqWalls = eqDrawn.map((w) => w[0]);
// Each wall stands where Anna's click put it (piece A157): on the snap her page marked for the click
// when one was in reach, exactly, else a part of a pixel off the round number she aimed at. The
// string's values are read against where the walls are.
const eqAt = eqDrawn.map((w) => w[1][0]);
check(
  eqAt.every((x, i) =>
    eqSnaps[i] === null ? Math.abs(x - [11000, 11600, 13500, 14000][i]) < 25 : Math.round(x * 6400) === Math.round(Number(eqSnaps[i].split(' ')[0]) * 6400),
  ),
  `the four walls stand where Anna clicked (${eqAt.join(', ')}; snaps marked: ${eqSnaps.map((s) => s ?? 'none').join(', ')})`,
);
// The server shows a length to the model units' whole millimetre.
const shownNear = (texts, values) =>
  texts.length === values.length && texts.every((t, i) => t === `${parseFloat(t)} mm` && Math.abs(parseFloat(t) - values[i]) <= 0.5);
const eqFirst = [eqAt[1] - eqAt[0], eqAt[2] - eqAt[1], eqAt[3] - eqAt[2]];
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:dim"]').click();
await anna.waitForSelector(kindSelect);
// Each wall picked where it stands.
const eqRun = await makeDimension('horizontal', eqAt.map((x) => [x, 9100]), [12500, 10000]);
const runTexts = (page) => page.locator(`#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`).allTextContents();
for (const page of [anna, ben]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`);
}
const eqTexts = await runTexts(ben);
check(shownNear(eqTexts, eqFirst) && JSON.stringify(await runTexts(anna)) === JSON.stringify(eqTexts), `Anna dimensions the four walls as a string: about 600, 1900 and 500 mm (${eqTexts.join(', ')}) in both browsers`);

// Anna lets go of the third wall; Ben takes it.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !document.querySelector('#pv-side select[data-key="dim-layout"]'));
await clickPlan(anna, eqAt[2], 9100);
await anna.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`) && window.spare.claims?.get?.(id)?.person, eqWalls[2]);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !window.spare.claims?.get?.(id), eqWalls[2]);
await ben.waitForFunction((id) => !window.spare.claims?.get?.(id), eqWalls[2]);
await clickPlan(ben, eqAt[2], 9100);
await anna.waitForSelector(`g.element[data-id="${eqWalls[2]}"] text.claimt`);
pass('Anna lets go of the third wall and Ben takes it: Anna sees him working on it');

// Anna picks the string and makes its segments equal: the server names the wall in Ben's hands.
await clickPlan(anna, 12500, 10000);
await anna.waitForSelector(`#pv-canvas g.dim[data-dim="${eqRun.id}"][data-picked="yes"]`);
await anna.click('#pv-side [data-act="stackdimequal"]');
const eqRefusal = `#pv-side [data-problem="dim:${eqRun.id}"]`;
await anna.waitForSelector(eqRefusal);
const refusedWords = await anna.locator(eqRefusal).textContent();
check(
  refusedWords.includes(`Reference 3 (the reference line of ${eqWalls[2]}) cannot move`) && refusedWords.includes('Ben is working on it'),
  `Anna's "make the segments equal" is turned back, naming the wall Ben is working on (${refusedWords})`,
);
check(JSON.stringify(await runTexts(ben)) === JSON.stringify(eqTexts), 'and nothing moved');

// Ben lets go; Anna makes them equal; both see three equal segments and the walls where they went.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"] text.claimt`), eqWalls[2]);
await anna.click('#pv-side [data-act="stackdimequal"]');
// A third of the run each: the inner walls go to a third and two thirds of the way along it.
const eqThird = (eqAt[3] - eqAt[0]) / 3;
const startOf = (ids) => ids.map((w) => Number(window.spare.elements.get(w).el.recipe.args.start[0].split(':').pop()) / 6400);
for (const page of [anna, ben]) {
  await page.waitForFunction(
    ([at, texts]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join('|') !== texts.join('|'),
    [`#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`, eqTexts],
  );
}
const eqEqual = await runTexts(ben);
check(
  shownNear(eqEqual, [eqThird, eqThird, eqThird]) && JSON.stringify(await runTexts(anna)) === JSON.stringify(eqEqual),
  `Ben lets go and Anna makes the segments equal: both browsers show three of ${eqEqual[0]}, a third of the run`,
);
const eqInner = await ben.evaluate(startOf, [eqWalls[1], eqWalls[2]]);
check(
  Math.abs(eqInner[0] - (eqAt[0] + eqThird)) < 0.001 && Math.abs(eqInner[1] - (eqAt[0] + 2 * eqThird)) < 0.001,
  `in Ben's browser the inner walls are at a third and two thirds of the run (${eqInner.join(', ')})`,
);
const equalNow = (await dimListing()).find((d) => d.id === eqRun.id);
// Equal to the grid's step: exactly when the run is a whole number of steps three times over, else
// shared out to within one step (what the server's `holds` says).
const eqExact = Math.round((eqAt[3] - eqAt[0]) * 6400) % 3 === 0;
check(
  equalNow.equalities[0]?.holds === true && equalNow.equalities[0]?.equal === eqExact,
  `the server holds the three segments equal to the step (${eqExact ? 'exactly' : 'within one step: the run is not three whole shares'})`,
);
await anna.waitForSelector('#pv-side [data-dim-equal]');
const eqWords = eqExact ? ': equal' : ': equal to the step';
check((await anna.locator('#pv-side [data-dim-equal]').textContent()).endsWith(eqWords), `Anna's palette says they are${eqWords.slice(1)}`);
await shot(ben, 'ben-equal');

// One step: Anna's undo puts both walls back and the equality goes.
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'dimension.equalize');
await anna.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) {
  await page.waitForFunction(
    ([at, texts]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join('|') === texts.join('|'),
    [`#pv-canvas g.dim[data-dim="${eqRun.id}"] text.dimt[data-segment]`, eqTexts],
  );
}
await ben.waitForFunction(
  ([ids, at]) => ids.map((w) => Number(window.spare.elements.get(w).el.recipe.args.start[0].split(':').pop()) / 6400).join() === at.join(),
  [[eqWalls[1], eqWalls[2]], [eqAt[1], eqAt[2]]],
);
pass("Anna's undo puts both walls back in one step, in Ben's browser too");

// Anna deletes what she made: the four dimensions, then the eight walls.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
for (const made of [eqRun, acute, corner, across]) {
  const [mx, my] = await anna.evaluate((id) => {
    const d = window.spare.dimensions.list.find((x) => x.id === id);
    const at = d.figure.kind === 'arc' ? d.figure.middle : d.segments[0].middle;
    return [Number(at.x.split(':').pop()) / 6400, Number(at.y.split(':').pop()) / 6400];
  }, made.id);
  // The band along a line or an arc is picked; the text on it is not, so the click is just off it.
  await clickPlan(anna, mx, my);
  await anna.waitForSelector(`#pv-canvas g.dim[data-dim="${made.id}"][data-picked="yes"]`);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`#pv-canvas g.dim[data-dim="${id}"]`), made.id);
}
for (const id of eqWalls) {
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  await pickAt(anna, id, 0.5);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((wall) => !document.querySelector(`g.element[data-id="${wall}"]`), id);
}
for (const id of angGrids) {
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const bubble = await boxOf(anna.locator(`${gridGroup(id)} circle.bub`), `grid ${id}'s bubble`);
  await anna.mouse.click(bubble.x + bubble.width / 2, bubble.y + bubble.height / 2);
  await anna.waitForSelector(`${gridGroup(id)}[data-picked="yes"]`);
  await anna.waitForSelector('#ribbon >> text=Delete');
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((at) => !document.querySelector(at), gridGroup(id));
}
check((await dimListing()).length === 0, 'Anna deletes the dimensions, the walls and the grids, and the server lists no dimension');
await ben.click('#browser [data-act="view"][data-a="l1"]');
