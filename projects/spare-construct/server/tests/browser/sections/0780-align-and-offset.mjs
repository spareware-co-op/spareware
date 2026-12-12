console.log('\n   Align and offset');
// Covers: app/tools/modify/align.js app/tools/modify/offset.js app/tools/modify/lines.js
//   app/tools/modify/common.js app/tools/annotate/detail.js crates/construct-modify/src/align.rs
//   crates/construct-api/src/cloud/modify.rs crates/construct-modify/src/ends.rs
//   crates/construct-modify/src/chain.rs
// Anna makes a level of her own and opens its plan, finds clear ground on it (nothing drawn there
// that a click could take, such as the model's grids) and draws a wall and two grid lines in it,
// one along the wall and one across it. With Align she clicks the grid along the wall, then the
// wall: Prefer chooses which of the wall's lines lands on the grid wherever on the wall she clicks
// (its centre line, the finish face or the core face on her side), each read exactly in both
// browsers and undone. With Ctrl the reference is kept for the next click. A grid across the reference is turned away in words. The grid across the wall as the
// reference and the wall near its end: that end alone moves onto it; undone. With Offset, 500 mm
// and Copy on, a click on one
// side of the wall makes a copy 500 mm to that side; with Copy off, a click beside the grid along
// the wall moves it 1 m to that side. A reference plane is offset 1 m, then aligned back onto a
// detail line drawn with the Detail Line tool, each exactly. With Tab, an L of two joined walls is
// offset 300 mm in as one chain, meeting at its own corner, exactly; a room's four walls with a
// partition across them (a T at each end) are offset 50 mm in as one closed chain, the partition
// left out. Every body is the server's in both browsers.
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
  const points = [[600, 1000], [2400, 1000], [1500, 1000], [0, 2000], [3000, 2000], [2800, 2000], [3500, 0], [3500, 3000], [3500, 1500], [1500, 500],
    [200, 2300], [1000, 2300], [1800, 2300], [200, 2800], [1000, 2800], [1800, 2800], [1000, 3800],
    [2000, 1400], [2600, 1400], [3200, 1400], [3200, 2050], [3200, 2700], [2600, 1450], [2600, 1700], [2900, 2050],
    [200, 3200], [1800, 3200], [1800, 3600], [200, 3600], [1000, 3200], [1000, 3600], [600, 3220]];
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
// A stud partition: 12.5 mm board each side of a 90 mm core, so its faces, its core's faces and its
// centre line are each a different line for Prefer to choose between.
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
    check(ok(got), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)})`);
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

// Which of the wall's lines along it lie on `y` (model millimetres), read exactly from the record a
// page holds and its type's core, as lines.js names them: `face`, `centre`, `core-face`,
// `core-centre`.
const aoLinesOn = (page, y) =>
  page.evaluate(
    ([id, want]) => {
      const piece = window.spare.elements.get(id);
      const args = piece?.fill?.recipe?.args;
      const core = window.spare.wallTypes?.view?.types?.find((t) => t.id === piece?.el.props?.['@type'])?.assembly?.core;
      if (!args?.layers || !core) return null;
      const mm = (text) => Number(String(text).split(':').pop()) / 6400;
      // Along x: a line `across` from the location line lies at its y plus `across`, the wall's
      // left (-dy, dx) counted positive.
      const sign = Math.sign(mm(args.end[0]) - mm(args.start[0]));
      const base = mm(args.start[1]) + piece.el.placement.y;
      const faces = [mm(args.layers[0].exterior), mm(args.layers.at(-1).interior)];
      const cores = [mm(args.layers[core.exterior].exterior), mm(args.layers[core.interior - 1].interior)];
      const lines = [
        ...faces.map((a) => ['face', a]),
        ['centre', (faces[0] + faces[1]) / 2],
        ...cores.map((a) => ['core-face', a]),
        ['core-centre', (cores[0] + cores[1]) / 2],
      ];
      return lines.filter(([, a]) => Math.abs(base + sign * a - want) < 0.01).map(([what]) => what);
    },
    [aoWall, y],
  );
// Waits until both pages hold the wall with a line of the kind `what` on `y`, and none of `not`.
const aoOnGrid = async (y, what, not, label) => {
  for (const page of [anna, ben]) {
    let got = null;
    const ok = () => got && got.includes(what) && !not.some((kind) => got.includes(kind));
    for (let tries = 0; tries < 150 && !ok(); tries += 1) {
      await page.waitForTimeout(200);
      got = await aoLinesOn(page, y);
    }
    check(ok(), `${label} (${page === anna ? 'Anna' : 'Ben'}: on the grid ${JSON.stringify(got)})`);
  }
};
const aoThick = aoStart.bottom - aoStart.top;
const aoPrefer = async (prefer, clickY, what, not, label) => {
  await anna.selectOption('#pv-side [data-key="modify-prefer"]', prefer);
  await aoClick(anna, aoX + 2800, aoY + 2000);
  await anna.waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached' });
  await aoClick(anna, aoX + 1500, clickY);
  await aoOnGrid(aoY + 2000, what, not, label);
  await aoUndo();
  await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < got.near, 'and her undo takes it back');
};

// Align: the grid along the wall as the reference, then the wall. Prefer chooses which of the
// wall's lines a click anywhere on it takes, so each click is where the nearest line is another
// kind than the one preferred.
await aoTool(anna, 'align');
// Wall centres: a click a fifth of the wall's thickness in from its face, nearer its core face than
// the centre line.
await aoPrefer('centres', aoStart.bottom - aoThick / 5, 'centre', ['face', 'core-face'], "preferring wall centres, a click near the wall's face still brings its centre line onto the grid, in both browsers");
await shot(anna, 'anna-wall-aligned');
// Wall faces: a click a quarter of the thickness from the middle, nearer the core face than the
// finish face: the finish face on that side lands on the grid.
await aoPrefer('faces', aoStart.middle + aoThick / 4, 'face', ['core-face', 'centre'], 'preferring wall faces, the finish face on the side she clicks lands on the grid');
// Core faces: a click a tenth of the thickness from the middle, nearest the centre line: the core
// face on that side lands on the grid.
await aoPrefer('core-faces', aoStart.middle + aoThick / 10, 'core-face', ['face', 'centre'], "preferring core faces, the core's face on the side she clicks lands on the grid");
// Ctrl with the click keeps the reference for the next: still drawn, and still the tool's.
await anna.selectOption('#pv-side [data-key="modify-prefer"]', 'centres');
await aoClick(anna, aoX + 2800, aoY + 2000);
await anna.waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached' });
await anna.keyboard.down('Control');
await aoClick(anna, aoX + 1500, aoStart.middle);
await anna.keyboard.up('Control');
await aoOnGrid(aoY + 2000, 'centre', ['face'], 'with Ctrl, the click aligns the wall');
check(
  await anna.evaluate(() => Boolean(S.pend?.align) && Boolean(document.querySelector('#pv-canvas [data-align-reference-line]'))),
  'and the reference is kept for the next click',
);
await aoUndo();
await aoWallIs((got) => Math.abs(got.middle - aoStart.middle) < got.near, 'and her undo takes it back');
// Esc lets go of the reference, or, when the undo let go of it already, ends the tool: either way
// Align starts again from its first pick.
await anna.keyboard.press('Escape');
if (await anna.evaluate(() => S.tool !== 'align')) await aoTool(anna, 'align');
await anna.waitForFunction(() => S.tool === 'align' && !S.pend?.align);
// The reference's dashed line goes with it, and a line drawn over takes no click.
await anna.waitForFunction(() => !document.querySelector('#pv-canvas [data-align-reference-line]'));
pass('Esc lets go of the reference, and its dashed line goes');

// What Anna's page holds, and what is under a point of her plan, said when a step does not come.
const aoSay = async (what, x, y) => {
  const at = await onPlan(anna, x, y);
  const held = await anna.evaluate(([sx, sy]) => {
    const hit = document.elementFromPoint(sx, sy);
    return {
      tool: S.tool,
      pend: JSON.stringify(S.pend ?? null).slice(0, 300),
      toast: document.getElementById('toast-m')?.textContent,
      hint: document.getElementById('hint')?.textContent,
      under: hit?.closest?.('[data-id]')?.dataset.id ?? hit?.closest?.('[data-datum]')?.dataset.datum ?? hit?.tagName,
      focus: document.activeElement?.tagName,
    };
  }, [at.x, at.y]);
  console.log(`      ${what}: ${JSON.stringify(held)}`);
};
// A grid across the reference is turned away in words, and nothing is sent.
await aoClick(anna, aoX + 2800, aoY + 2000);
const aoPicked = await anna
  .waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached', timeout: 10000 })
  .then(() => true)
  .catch(() => false);
if (!aoPicked) await aoSay('after the click on the grid along the wall', aoX + 2800, aoY + 2000);
check(aoPicked, 'the grid along the wall is picked as the reference');
// What the page does with the next click, event by event: each notice it says, and at each
// pointer event what is under the pointer and which reference it holds (said if it is not turned away).
await anna.evaluate(() => {
  const log = [];
  window.aoLog = log;
  const ref = () => (S.pend?.align ? `${S.pend.align.id}/${S.pend.align.what}` : 'none');
  new MutationObserver(() => log.push(`notice: ${document.getElementById('toast-m')?.textContent}; ref ${ref()}`)).observe(document.getElementById('toast-m'), { childList: true, characterData: true, subtree: true });
  for (const kind of ['pointerdown', 'pointerup', 'click']) {
    window.addEventListener(kind, (event) => {
      const hit = document.elementFromPoint(event.clientX, event.clientY);
      const owner = hit?.closest?.('[data-id]')?.dataset.id ?? 'none';
      log.push(`${kind} on ${hit?.tagName}.${hit?.getAttribute('class') ?? ''} (element ${owner}); ref ${ref()}`);
      setTimeout(() => log.push(`after ${kind}: ref ${ref()}`), 0);
    }, true);
  }
});
await aoClick(anna, aoX + 3500, aoY + 1500);
const aoTurned = await anna
  .waitForFunction(() => /does not run the same way/.test(document.getElementById('toast-m')?.textContent ?? ''), null, { timeout: 10000 })
  .then(() => true)
  .catch(() => false);
if (!aoTurned) {
  await aoSay('after the click on the grid across it', aoX + 3500, aoY + 1500);
  console.log(`      what the page did with that click: ${JSON.stringify(await anna.evaluate(() => window.aoLog))}`);
}
check(aoTurned, 'the grid across it is turned away in words');
await anna.waitForFunction(() => !document.querySelector('#pv-canvas [data-align-reference-line]'));
check(await anna.evaluate(() => S.tool === 'align'), 'the tool stays on');
pass('a line across the reference is turned away in words, nothing moves, and the tool goes back to its first pick');

// A wall's end aligned on its own (piece A212): the grid across the wall as the reference, then the
// wall near its end: only that end moves, onto the grid, and the wall grows; undone.
// The wall's ends along x as a page holds its record, in model millimetres.
const aoEndsX = (page) =>
  page.evaluate((id) => {
    const piece = window.spare.elements.get(id);
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    const { start, end } = piece?.el.recipe.args ?? {};
    return start && end ? [mm(start[0]) + piece.el.placement.x, mm(end[0]) + piece.el.placement.x] : null;
  }, aoWall);
const aoEndsAre = async (want, label) => {
  for (const page of [anna, ben]) {
    let got = null;
    for (let tries = 0; tries < 150; tries += 1) {
      got = await aoEndsX(page);
      if (got && Math.abs(got[0] - want[0]) < 0.01 && Math.abs(got[1] - want[1]) < 0.01) break;
      await page.waitForTimeout(200);
    }
    check(got && Math.abs(got[0] - want[0]) < 0.01 && Math.abs(got[1] - want[1]) < 0.01, `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)})`);
  }
};
const aoEndsBefore = await aoEndsX(anna);
await aoClick(anna, aoX + 3500, aoY + 1500);
await anna.waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached' });
await aoClick(anna, aoX + 2300, aoStart.middle);
await aoEndsAre([aoEndsBefore[0], aoX + 3500], "Anna aligns the wall's end onto the grid across it: that end alone moves, in both browsers");
await aoUndo();
await aoEndsAre(aoEndsBefore, 'and her undo takes the wall back to its length');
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

// A reference plane (made by its command: the page has no reference plane tool yet) along x at
// 2.8 m, and a detail line drawn with the Detail Line tool along x at 2.3 m. Offset, Copy still
// off and 1 m, moves the plane 1 m down the plan; Align with the detail line as the reference
// brings it back onto the detail line. Each read exactly from the records the pages hold.
const aoPlane = 'P-ao';
await anna.evaluate(
  ([id, x0, x1, y]) => window.spare.edit('plane.create', { plane: id, name: null, x0: `${x0} mm`, y0: `${y} mm`, x1: `${x1} mm`, y1: `${y} mm` }),
  [aoPlane, aoX + 200, aoX + 1800, aoY + 2800],
);
const aoPlaneY = (page) => page.evaluate((id) => {
  const g = document.querySelector(`#pv-canvas g.datum[data-datum="${id}"]`);
  return g ? [Number(g.dataset.y0), Number(g.dataset.y1)] : null;
}, aoPlane);
const aoPlaneAt = async (y, label) => {
  for (const page of [anna, ben]) {
    let got = null;
    for (let tries = 0; tries < 150; tries += 1) {
      got = await aoPlaneY(page);
      if (got && got[0] === y && got[1] === y) break;
      await page.waitForTimeout(200);
    }
    check(got && got[0] === y && got[1] === y, `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)})`);
  }
};
await aoPlaneAt(aoY + 2800, 'a reference plane stands along x at 2.8 m');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:detail-line"]').click();
await anna.waitForFunction(() => S.tool === 'detail-line');
await aoClick(anna, aoX + 200, aoY + 2300);
await aoClick(anna, aoX + 1800, aoY + 2300);
const aoDetail = await anna
  .waitForFunction(
    (y) => (window.spare.detail?.listing?.lines ?? []).find((l) => l.points.length === 2 && l.points.every((p) => Number(String(p.y).split(':').pop()) / 6400 === y))?.id ?? null,
    aoY + 2300,
    { timeout: 30000 },
  )
  .then((handle) => handle.jsonValue());
await anna.evaluate(() => ACT.seltool());
pass(`Anna draws a detail line (${aoDetail}) along x at 2.3 m`);
await aoTool(anna, 'offset');
check(
  (await anna.locator('#pv-side [data-key="modify-offsetCopy"]').isChecked()) === false &&
    (await anna.locator('#pv-side [data-key="modify-offsetDistance"]').inputValue()) === '1 m',
  'Offset keeps Copy off and 1 m from its last use',
);
await aoClick(anna, aoX + 1000, aoY + 2800 + (await aoNear(anna)) * 1.5);
await aoPlaneAt(aoY + 3800, 'Offset moves the reference plane 1 m down the plan, exactly, in both browsers');
await anna.keyboard.press('Escape');
await aoTool(anna, 'align');
await aoClick(anna, aoX + 1000, aoY + 2300);
await anna.waitForSelector('#pv-canvas [data-align-reference-line]', { state: 'attached' });
await aoClick(anna, aoX + 1000, aoY + 3800);
await aoPlaneAt(aoY + 2300, 'Align with the detail line as the reference brings the plane onto it, exactly, in both browsers');
await anna.keyboard.press('Escape');

// A chain of walls offset at once (piece A214): an L, (2000, 1400)-(3200, 1400) and (3200, 1400)-
// (3200, 2700), joined at its corner, in the ground between the wall's copy, the grid along it (now at
// 3 m) and the grid across it. Offset, Copy off and 300 mm; Tab turns the chain on; a click on the
// first wall's inner half moves both walls 300 mm in, meeting at their own corner, read exactly from
// the records both pages hold.
const aoChain = ['W-aoc1', 'W-aoc2'];
await anna.evaluate(
  ([ids, level, x, y]) => {
    window.spare.edit('wall.draw', { element: ids[0], type: 'wall-concrete-200', level, start: [`${x + 2000} mm`, `${y + 1400} mm`], end: [`${x + 3200} mm`, `${y + 1400} mm`], height: '3000 mm' });
    window.spare.edit('wall.draw', { element: ids[1], type: 'wall-concrete-200', level, start: [`${x + 3200} mm`, `${y + 1400} mm`], end: [`${x + 3200} mm`, `${y + 2700} mm`], height: '3000 mm' });
  },
  [aoChain, aoLevel.level, aoX, aoY],
);
// A wall's ends as a page holds its record, in model millimetres: [[x, y], [x, y]].
const aoWallEnds = (page, id) =>
  page.evaluate((one) => {
    const piece = window.spare.elements.get(one);
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    const { start, end } = piece?.el.recipe.args ?? {};
    const { x, y } = piece?.el.placement ?? {};
    return start && end ? [[mm(start[0]) + x, mm(start[1]) + y], [mm(end[0]) + x, mm(end[1]) + y]] : null;
  }, id);
const aoChainIs = async (want, label, ids = aoChain) => {
  for (const page of [anna, ben]) {
    let got = null;
    const same = () => got.every((ends, k) => ends && ends.every((p, j) => p.every((v, i) => Math.abs(v - want[k][j][i]) < 0.01)));
    for (let tries = 0; tries < 150; tries += 1) {
      got = await Promise.all(ids.map((id) => aoWallEnds(page, id)));
      if (same()) break;
      await page.waitForTimeout(200);
    }
    check(same(), `${label} (${page === anna ? 'Anna' : 'Ben'}: ${JSON.stringify(got)})`);
  }
};
await aoChainIs(
  [[[aoX + 2000, aoY + 1400], [aoX + 3200, aoY + 1400]], [[aoX + 3200, aoY + 1400], [aoX + 3200, aoY + 2700]]],
  'two walls stand joined in an L',
);
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.element[data-id="${aoChain[1]}"] .body`);
await aoTool(anna, 'offset');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('300 mm');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Tab');
await anna.waitForFunction(() => /chain of joined walls to/.test(document.getElementById('hint')?.textContent ?? ''));
pass('Tab turns the chain on, and the prompt says so');
await aoClick(anna, aoX + 2600, aoY + 1450);
await aoChainIs(
  [[[aoX + 2000, aoY + 1700], [aoX + 2900, aoY + 1700]], [[aoX + 2900, aoY + 1700], [aoX + 2900, aoY + 2700]]],
  'with Tab, Offset moves the chain 300 mm in, the walls meeting at their own corner, exactly, in both browsers',
);
await anna.keyboard.press('Escape');

// A room of four stud walls, (200, 3200) to (1800, 3600), beyond the grid along the wall, with a
// partition across it from the middle of its south wall to the middle of its north wall (a T at
// each end). With Tab, a click inside the south wall offsets the room's four walls 50 mm in as one
// closed chain, meeting at their own
// corners; the partition, joined to them at their middles, is not in the chain and stays. The west
// wall is drawn last, while Anna's asks for the south and north walls' fillings are held, and she
// clicks before they come: her page still holds their fillings from before the west wall joined
// them, and the chain must wait for the new ones (it once stopped there and moved three walls).
const aoRoom = ['W-aor1', 'W-aor2', 'W-aor3', 'W-aor4'];
const aoPart = 'W-aorp';
await anna.evaluate(
  ([ids, part, level, x, y]) => {
    const corners = [[200, 3200], [1800, 3200], [1800, 3600], [200, 3600]];
    const at = ([cx, cy]) => [`${x + cx} mm`, `${y + cy} mm`];
    ids.slice(0, 3).forEach((element, k) => {
      const [start, end] = [corners[k], corners[(k + 1) % 4]];
      window.spare.edit('wall.draw', { element, type: 'wall-partition-stud-90', level, start: at(start), end: at(end), height: '3000 mm' });
    });
    window.spare.edit('wall.draw', { element: part, type: 'wall-partition-stud-90', level, start: at([1000, 3200]), end: at([1000, 3600]), height: '3000 mm' });
  },
  [aoRoom, aoPart, aoLevel.level, aoX, aoY],
);
const aoRoomAt = (inset) => {
  const [x0, y0, x1, y1] = [aoX + 200 + inset, aoY + 3200 + inset, aoX + 1800 - inset, aoY + 3600 - inset];
  return [[[x0, y0], [x1, y0]], [[x1, y0], [x1, y1]], [[x1, y1], [x0, y1]], [[x0, y1], [x0, y0]]];
};
const aoPartAt = [[[aoX + 1000, aoY + 3200], [aoX + 1000, aoY + 3600]]];
await aoChainIs(aoRoomAt(0).slice(0, 3), 'three walls of a room stand', aoRoom.slice(0, 3));
await aoChainIs(aoPartAt, 'with a partition across it, joined at the middles of two of them', [aoPart]);
for (const page of [anna, ben]) {
  await page.waitForFunction(
    (part) => (window.spare.elements.get(part)?.fill?.recipe?.args?.joins?.with ?? []).length >= 2,
    aoPart,
  );
}
// Anna's asks for the south and north walls' fillings, from here on, are held until let through.
const aoHeld = { asked: new Set(), gates: [], open: false };
const aoHeldRoute = /\/filled\/(W-aor[13])(\?|$)/;
const aoHold = async (route) => {
  if (route.request().method() !== 'GET') return route.fallback();
  aoHeld.asked.add(route.request().url().match(aoHeldRoute)[1]);
  try {
    const response = await route.fetch();
    if (!aoHeld.open) await new Promise((done) => aoHeld.gates.push(done));
    await route.fulfill({ response });
  } catch {
    // the page was closed while it was held
  }
};
await anna.route(aoHeldRoute, aoHold);
await anna.evaluate(
  ([id, level, x, y]) =>
    window.spare.edit('wall.draw', { element: id, type: 'wall-partition-stud-90', level, start: [`${x + 200} mm`, `${y + 3600} mm`], end: [`${x + 200} mm`, `${y + 3200} mm`], height: '3000 mm' }),
  [aoRoom[3], aoLevel.level, aoX, aoY],
);
await aoChainIs(aoRoomAt(0), 'a room of four walls stands', aoRoom);
await until(async () => aoHeld.asked.size, (n) => n === 2, "Anna's page asks again for the south and north walls' fillings once the west wall joins them");
await aoTool(anna, 'offset');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').fill('50 mm');
await anna.locator('#pv-side [data-key="modify-offsetDistance"]').press('Enter');
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Tab');
await anna.waitForFunction(() => /chain of joined walls to/.test(document.getElementById('hint')?.textContent ?? ''));
await aoClick(anna, aoX + 600, aoY + 3220);
// The fillings come after her click.
aoHeld.open = true;
for (const letThrough of aoHeld.gates) letThrough();
await aoChainIs(aoRoomAt(50), "with Tab, Offset moves the room's four walls 50 mm in as one chain, meeting at their own corners, in both browsers", aoRoom);
await aoChainIs(aoPartAt, 'and the partition joined at their middles is not in the chain: it stays', [aoPart]);
await anna.unroute(aoHeldRoute, aoHold);
await anna.keyboard.press('Escape');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built through align and offset matches the server's`);
}
