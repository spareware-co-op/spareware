console.log('\n   Align and offset');
// Covers: app/tools/modify/align.js app/tools/modify/offset.js app/tools/modify/lines.js
//   app/tools/modify/common.js app/tools/annotate/detail.js crates/construct-modify/src/align.rs
//   crates/construct-api/src/cloud/modify.rs
// Anna makes a level of her own and opens its plan, finds clear ground on it (nothing drawn there
// that a click could take, such as the model's grids) and draws a wall and two grid lines in it,
// one along the wall and one across it. With Align, preferring wall centres, she clicks the grid
// along the wall, then the wall: its centre lands on the grid line, in Ben's browser too, and one
// undo takes it back. Preferring faces, the face she clicks nearer lands on the grid instead; undone. A grid
// across the reference is turned away in words. With Offset, 500 mm and Copy on, a click on one
// side of the wall makes a copy 500 mm to that side; with Copy off, a click beside the grid along
// the wall moves it 1 m to that side. Every body is the server's in both browsers.
// A level of her own (the align deck, 50 m up, so its plan holds nothing of the building) and its
// floor plan, opened on both pages, on the Architecture discipline and tab.
const aoLevel = { level: 'AO-L', name: 'Align deck', elevation: '50000 mm' };
const aoPlan = 'V-ao';
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), aoLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === aoLevel.level), 'the align deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Align deck plan', level }),
  [aoPlan, aoLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === aoPlan), "the align deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Align deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, aoPlan);
  await page.waitForSelector('#pv-canvas svg');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
}
await anna.keyboard.press('Escape');
const aoKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const aoDatums = (page) => page.evaluate(() => [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].map((g) => g.dataset.datum));
const aoDatumsBefore = await aoDatums(anna);
const aoClick = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  await page.mouse.click(at.x, at.y);
};
// Clear ground on Anna's plan for the section's clicks: at each point it clicks, and 8 pixels round
// it, the plan's own paper, so no grid of the model's, section's mark or other thing drawn is taken
// by a click. `[aoX, aoY]` is the corner the points are from, in model millimetres, on a 500 mm
// lattice.
// Zoom to fit, by the plan's own button, so the most of the plan is on screen.
for (const page of [anna, ben]) await page.click('.rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForTimeout(300);
// The deck holds nothing of the building, but the model's grid lines and the sections' marks are
// drawn on every plan, and the earlier sections leave more of them: fitted to them, the plan may have
// no clear ground left between them. So both pages pan, by middle drags as a person does, until
// the plan's middle is 8 m past the right of everything drawn: the section works there, on bare
// paper, whatever came before it.
const aoBeyond = await anna.evaluate(() => {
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
const aoPanTo = async (page, [mx, my]) => {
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
for (const page of [anna, ben]) await aoPanTo(page, aoBeyond);
const [aoX, aoY] = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const shown = document.querySelector('#pv-canvas').getBoundingClientRect();
  const toModel = (sx, sy) => {
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse());
  };
  const toScreen = (x, y) => {
    const point = svg.createSVGPoint();
    point.x = x;
    point.y = y;
    return point.matrixTransform(svg.getScreenCTM());
  };
  const a = toModel(shown.x + 40, shown.y + 40);
  const b = toModel(shown.x + shown.width - 40, shown.y + shown.height - 40);
  const from = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) };
  const to = { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) };
  const taken = (x, y) => {
    const at = toScreen(x, y);
    return [[0, 0], [8, 0], [-8, 0], [0, 8], [0, -8]].some(([dx, dy]) => {
      const hit = document.elementFromPoint(at.x + dx, at.y + dy);
      if (!hit || !hit.closest('#pv-canvas')) return true;
      return Boolean(hit.closest('[data-id], [data-datum], [data-detail], [data-section], .secmark, .dim, .spot-mark, .note, .dtl, .sel-box'));
    });
  };
  // Every point the section clicks or reads, from the corner: the wall's ends and middle, the two
  // grids' ends, the reference's click, a point on the cross grid, and the copy's line.
  const points = [[600, 1000], [2400, 1000], [1500, 1000], [0, 2000], [3000, 2000], [2800, 2000], [3500, 0], [3500, 3000], [3500, 1500], [1500, 500]];
  const clear = (x0, y0) => !points.some(([x, y]) => taken(x0 + x, y0 + y));
  for (let y0 = Math.ceil((from.y + 300) / 500) * 500; y0 + 3600 <= to.y; y0 += 500) {
    for (let x0 = Math.ceil((from.x + 300) / 500) * 500; x0 + 4100 <= to.x; x0 += 500) if (clear(x0, y0)) return [x0, y0];
  }
  return [null, null, from, to];
});
if (aoX === null) {
  // What covers the plan, by what a click there would take: a count of each kind of thing hit.
  const covered = await anna.evaluate(() => {
    const shown = document.querySelector('#pv-canvas').getBoundingClientRect();
    const seen = {};
    for (let i = 1; i < 10; i += 1) {
      for (let j = 1; j < 10; j += 1) {
        const hit = document.elementFromPoint(shown.x + (shown.width * i) / 10, shown.y + (shown.height * j) / 10);
        const owner = hit?.closest('[data-id], [data-datum], [data-detail], [data-section]');
        const what = `${hit?.tagName}.${hit?.getAttribute('class') ?? ''} ${owner ? JSON.stringify({ ...owner.dataset }).slice(0, 120) : ''}`;
        seen[what] = (seen[what] ?? 0) + 1;
      }
    }
    const svg = document.querySelector('#pv-canvas svg');
    const corner = (sx, sy) => {
      const point = svg.createSVGPoint();
      point.x = sx;
      point.y = sy;
      const at = point.matrixTransform(svg.getScreenCTM().inverse());
      return [Math.round(at.x), Math.round(at.y)];
    };
    const extent = [corner(shown.x, shown.y), corner(shown.x + shown.width, shown.y + shown.height)];
    return { extent, seen, hint: document.getElementById('hint')?.textContent, view: S.view, screen: S.screen, title: document.getElementById('h-view')?.textContent };
  });
  console.log(`      what covers Anna's plan: ${JSON.stringify(covered)}`);
}
check(aoX !== null, `clear ground is found on Anna's plan (${aoX}, ${aoY})`);

// The wall, along x 1 m into the ground, and the grids: one along it 1 m on, one across it.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
// Its own type, whatever an earlier section left chosen (the wall tool keeps the last type): a stud
// partition, 12.5 mm board each side of a 90 mm core, so its faces, its core's faces and its centre
// line are each a different line.
await anna.selectOption('#pv-side select[data-key="wall-type"]', 'wall-partition-stud-90');
// The align deck is the top level, so the wall is given a height, not a level above to reach: on
// the options bar, where the wall tool's top and height are.
await anna.selectOption('#optbar select[data-key="wall-top"]', '');
await anna.waitForSelector('#optbar input[data-key="wall-height"]:not([disabled])');
await anna.locator('#optbar input[data-key="wall-height"]').fill('3000 mm');
await anna.locator('#optbar input[data-key="wall-height"]').press('Enter');
await anna.waitForFunction(() => window.spare.wallTool.top === '' && window.spare.wallTool.height === '3000 mm');
await aoClick(anna, aoX + 600, aoY + 1000);
await aoClick(anna, aoX + 2400, aoY + 1000);
// The wall drawn, once the server has built it; else what the page holds, said.
let aoWall = null;
for (let tries = 0; tries < 150 && !aoWall; tries += 1) {
  aoWall = await anna.evaluate(
    (known) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id) && p.shape)?.el.id ?? null,
    aoKnown,
  );
  if (!aoWall) await anna.waitForTimeout(200);
}
if (!aoWall) {
  const said = await anna.evaluate((known) => ({
    tool: S.tool,
    pend: S.pend,
    pending: window.spare.pending.length,
    problem: document.querySelector('[data-problem="wall-draw"]')?.textContent ?? '',
    toast: document.getElementById('toast-m')?.textContent,
    hint: document.getElementById('hint')?.textContent,
    level: window.spare.level,
    view: window.spare.openView,
    added: [...window.spare.elements.values()].filter((p) => !known.includes(p.el.id)).map((p) => [p.el.id, p.el.recipe.op, Boolean(p.shape)]),
  }), aoKnown);
  console.log(`      Anna's page: ${JSON.stringify(said)}`);
}
await anna.keyboard.press('Escape');
check(aoWall !== null, `Anna draws a wall on the align deck (${aoWall})`);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:grid"]');
await anna.waitForFunction(() => S.tool === 'grid');
// A new grid of this page's, found by where it runs once it is drawn: its id, or null.
const aoGridAt = (page, [x0, y0, x1, y1]) =>
  page.evaluate(
    ([before, want]) =>
      [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].find(
        (g) => !before.includes(g.dataset.datum) && ['x0', 'y0', 'x1', 'y1'].every((k, i) => Math.abs(Number(g.dataset[k]) - want[i]) < 1),
      )?.dataset.datum ?? null,
    [aoDatumsBefore, [x0, y0, x1, y1]],
  );
const aoGrid = async (line) => {
  await aoClick(anna, line[0], line[1]);
  await aoClick(anna, line[2], line[3]);
  for (let tries = 0; tries < 150; tries += 1) {
    const id = await aoGridAt(anna, line);
    if (id) return id;
    await anna.waitForTimeout(200);
  }
  const said = await anna.evaluate((before) => ({
    tool: S.tool,
    pend: S.pend,
    toast: document.getElementById('toast-m')?.textContent,
    hint: document.getElementById('hint')?.textContent,
    datums: [...document.querySelectorAll('#pv-canvas g.datum[data-datum]')].filter((g) => !before.includes(g.dataset.datum)).map((g) => ({ ...g.dataset })),
  }), aoDatumsBefore);
  console.log(`      Anna's page: ${JSON.stringify(said)}`);
  throw new Error(`FAILED: a grid along ${line.join(', ')}`);
};
const aoAlong = await aoGrid([aoX, aoY + 2000, aoX + 3000, aoY + 2000]);
await aoGrid([aoX + 3500, aoY, aoX + 3500, aoY + 3000]);
await anna.keyboard.press('Escape');
await anna.keyboard.press('Escape');
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${aoWall}"] .body`);
pass(`Anna draws a wall (${aoWall}) and two grid lines in it`);

// The wall's drawn box on a page, in plan millimetres: its middle and its edges across y.
const aoAcross = async (page) => {
  const found = await box(page, aoWall);
  const top = await page.evaluate(([sx, sy]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse()).y;
  }, [found.x, found.y]);
  const bottom = await page.evaluate(([sx, sy]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = sx;
    point.y = sy;
    return point.matrixTransform(svg.getScreenCTM().inverse()).y;
  }, [found.x, found.y + found.height]);
  return { top, bottom, middle: (top + bottom) / 2 };
};
// Two pixels of a page's plan, in millimetres: how near a drawn edge is read.
const aoNear = async (page) => 2000 / Math.abs((await onPlan(page, 0, 1000)).y - (await onPlan(page, 0, 0)).y);
// Waits until both pages show the wall so: `ok` of its box across y, within `near` millimetres.
const aoWallIs = async (ok, label) => {
  for (const page of [anna, ben]) {
    let got;
    const near = Math.max(15, await aoNear(page));
    for (let tries = 0; tries < 150; tries += 1) {
      got = await aoAcross(page);
      got.near = near;
      if (ok(got)) break;
      await page.waitForTimeout(200);
    }
    // What the page said, if the move did not come: the tool's refusal and the notice.
    const said = ok(got) ? '' : await page.evaluate(() => `; the page says ${document.querySelector('#pv-side [data-problem="modify"]')?.textContent || document.getElementById('toast-m')?.textContent || 'nothing'}`);
    check(ok(got), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)}${said})`);
  }
};
const aoStart = await aoAcross(anna);
const aoTool = async (page, tool) => {
  await page.locator('#ribbon [data-rb-tab="mod"]').click();
  await page.locator(`#ribbon [data-rb-body="mod"] [data-act="dtool"][data-a="architecture:${tool}"]`).click();
  await page.waitForSelector(`#pv-side [data-modify-tool="${tool}"]`);
};
// Her undo, waited for both ways: nothing of hers pending before the click, and after it the undo
// taken by the server (it is her next redo) before the section goes on.
const aoUndo = async () => {
  await anna.waitForFunction(() => window.spare.pending.length === 0);
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.redo?.cmd === 'edit.undo');
};

// Align, preferring wall centres: the grid along the wall, then the wall.
await aoTool(anna, 'align');
await anna.selectOption('#pv-side [data-key="modify-prefer"]', 'centres');
await aoClick(anna, aoX + 2800, aoY + 2000);
await anna.waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached' });
await aoClick(anna, aoX + 1500, aoStart.middle);
await aoWallIs((got) => Math.abs(got.middle - (aoY + 2000)) < got.near, "Anna aligns the wall's centre onto the grid line, and both browsers show it there");
await shot(anna, 'anna-wall-aligned');
await aoUndo();
await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < got.near, 'her undo takes the align back');

// Preferring faces: the face nearer her click lands on the grid line.
await anna.selectOption('#pv-side [data-key="modify-prefer"]', 'faces');
await aoClick(anna, aoX + 2800, aoY + 2000);
const aoFaceAt = [aoX + 1500, aoStart.bottom - (aoStart.bottom - aoStart.top) / 5];
// What is under the click and what the tool holds, said if the face does not land.
const aoFaceUnder = await anna.evaluate(async ([sel, x, y]) => {
  const svg = document.querySelector(sel);
  const point = svg.createSVGPoint();
  point.x = x;
  point.y = y;
  const at = point.matrixTransform(svg.getScreenCTM());
  const hit = document.elementFromPoint(at.x, at.y);
  return { under: hit ? `${hit.localName}.${String(hit.className?.baseVal ?? hit.className)} in ${hit.closest('[data-id]')?.dataset.id ?? hit.closest('[data-datum]')?.dataset.datum ?? 'nothing'}` : 'nothing', held: Boolean(S.pend?.align), prefer: document.querySelector('#pv-side [data-key="modify-prefer"]')?.value };
}, ['#pv-canvas svg', ...aoFaceAt]);
await aoClick(anna, ...aoFaceAt);
const aoFaceSent = await anna.evaluate(() => ({ step: window.spare.steps?.undo?.cmd ?? null, pending: window.spare.pending.length, held: Boolean(S.pend?.align), tool: S.tool }));
await aoWallIs((got) => Math.abs(got.bottom - (aoY + 2000)) < got.near, `preferring faces, the face she clicks nearer lands on the grid line (before the click ${JSON.stringify(aoFaceUnder)}, after it ${JSON.stringify(aoFaceSent)})`);
await aoUndo();
await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < got.near, 'and her undo takes that back');

// A grid across the reference is turned away in words, and nothing is sent.
await aoClick(anna, aoX + 2800, aoY + 2000);
await aoClick(anna, aoX + 3500, aoY + 1500);
await anna.waitForFunction(() => /does not run the same way/.test(document.getElementById('toast-m')?.textContent ?? ''));
pass('a line across the reference is turned away in words');
await anna.keyboard.press('Escape');

// Offset, 500 mm, Copy on: a click on the wall's upper half makes a copy 500 mm up the plan.
await aoTool(anna, 'offset');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('500 mm');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
check(await anna.locator('#pv-side [data-key="modify-offsetCopy"]').isChecked(), 'Offset starts with Copy on');
const aoWalls = await anna.evaluate(() => [...window.spare.elements.keys()]);
await aoClick(anna, aoX + 1500, aoStart.top + (aoStart.bottom - aoStart.top) / 5);
const aoCopy = await ben
  .waitForFunction(
    (known) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id) && p.shape)?.el.id ?? null,
    aoWalls,
    { timeout: 30000 },
  )
  .then((handle) => handle.jsonValue());
const aoCopyBox = await boxOf(ben.locator(`g.element[data-id="${aoCopy}"] .body`), 'the offset copy');
const aoOld = await box(ben, aoWall);
const aoPer = (await onPlan(ben, 0, 1000)).y - (await onPlan(ben, 0, 0)).y;
check(Math.abs(aoOld.y - aoCopyBox.y - aoPer / 2) < 3, `the copy (${aoCopy}) is 500 mm from the wall, on the side she clicked, in Ben's browser`);
await shot(anna, 'anna-wall-offset-copy');

// Copy off: a click just below the grid along the wall moves it 1 m down the plan.
await anna.locator('#pv-side [data-key="modify-offsetCopy"]').uncheck();
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('1 m');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
// Three pixels below the grid's line: inside the band a click picks it by, on the side to go to.
await aoClick(anna, aoX + 2800, aoY + 2000 + (await aoNear(anna)) * 1.5);
for (const page of [anna, ben]) {
  await page.waitForFunction(([id, y]) => Number(document.querySelector(`#pv-canvas g.datum[data-datum="${id}"]`)?.dataset.y0) === y, [aoAlong, aoY + 3000], { timeout: 30000 });
}
pass('with Copy off, the grid line moves 1 m to the side she clicked, in both browsers');
await anna.keyboard.press('Escape');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through align and offset matches the server's`);
}
