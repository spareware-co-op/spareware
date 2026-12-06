console.log('\n   Select many');
// Covers: app/core/selection.js app/core/frame.js app/core/plan.js app/core/registry.js app/core/channel.js
//   app/core/undo.js app/tools/modify/common.js app/tools/architecture/grid.js app/connect.css
//   crates/construct-api/src/cloud/deleting.rs crates/construct-api/src/cloud/tool.rs
//   crates/construct-api/src/cloud/grids.rs crates/construct-api/src/cloud/modify.rs
// Anna makes a level of her own (the select deck, 50 m up), its plan, four walls on it (two across,
// one up, one slanted) and a grid line; both pages open that plan, and Anna's waits for the server's
// drawing of it, which comes under the live elements: every click and box below is made over it, as a
// person sees the plan once it has come. Grids and the marks of section and
// elevation views show on every level, so the deck keeps to the ground the sections before leave clear
// of them: the band along the top of the plan, and the strip from 8 m to 12 m across. She clicks a
// wall, adds a second with Ctrl and a click and the grid line the same way (the grid's tool registers
// its mark), and takes the first away with Shift and a click: the palette counts what is chosen by
// kind, the ribbon shows one Multi-select tab, and each is
// marked in her plan. A box drawn left to right (a window) chooses the two walls wholly inside it; the
// same box drawn right to left (a crossing) chooses what it touches; a crossing in the empty corner of
// the slanted wall's bounds chooses nothing, and one across its line chooses it. With Ctrl a box adds,
// and each wall chosen shows its outline over the drawing.
// The Move tool moves the three walls she has chosen by a typed distance in one entry, and both pages
// draw them moved; one undo takes all three back in both. Delete deletes the three walls in one
// entry, and both pages lose them; one undo brings all three back in both. Last, the slanted wall and
// the grid line deleted together: each by its own kind's command on the server, one step, and one
// undo brings both back in both pages.
const smLevel = { level: 'SM-L', name: 'Select deck', elevation: '50000 mm' };
const smPlan = 'VP-sm';
const smWalls = {
  'W-sa': [['8700', '-1700'], ['11700', '-1700']],
  'W-sb': [['8700', '1000'], ['11700', '1000']],
  'W-sc': [['9000', '2200'], ['9000', '5000']],
  'W-sd': [['500', '-2000'], ['2300', '-400']],
};
const smGrid = 'G-sm';
const smMine = [...Object.keys(smWalls), smGrid];
// What the page has chosen, sorted.
const smChosen = (page) =>
  page.evaluate(() => (S.sel ? (window.spare.selection.includes(S.sel) ? [...window.spare.selection] : [S.sel]) : []).sort());
const smWaitChosen = async (page, want, what) => {
  const wanted = [...want].sort().join();
  await page.waitForFunction((w) => (S.sel ? (window.spare.selection.includes(S.sel) ? [...window.spare.selection] : [S.sel]) : []).sort().join() === w, wanted).catch(() => {});
  const got = (await smChosen(page)).join();
  check(got === wanted, `${what} (chosen: ${got || 'nothing'})`);
};
// A point of the model, in millimetres, where a press in the page's plan reaches `wanted` (an
// element or a grid by its ID), or reaches nothing drawn at all (null): the first of `points`.
const smWhere = (page, wanted, points) =>
  page.evaluate(
    ([id, tries]) => {
      const svg = document.querySelector('#pv-canvas svg');
      for (const [x, y] of tries) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        const hit = document.elementFromPoint(at.x, at.y);
        if (!hit || !svg.contains(hit)) continue;
        const mark = hit.closest('g.element[data-id], g.datum.own, g.dim, g.note, g.spot-mark, g.secmark, g.dtl');
        const found = mark?.dataset.id ?? mark?.dataset.datum ?? null;
        if (id ? found === id : !mark) return [x, y];
      }
      return null;
    },
    [wanted, points],
  );
// Every mark of the plan, other than this section's own, whose drawing meets the model rectangle from
// `a` to `b`: none may, so what a box chooses here is this section's alone.
const smOthers = (page, a, b, mine) =>
  page.evaluate(
    ([from, to, own]) => {
      const svg = document.querySelector('#pv-canvas svg');
      const screen = ([x, y]) => {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        return point.matrixTransform(svg.getScreenCTM());
      };
      const [p, q] = [screen(from), screen(to)];
      const box = { left: Math.min(p.x, q.x), right: Math.max(p.x, q.x), top: Math.min(p.y, q.y), bottom: Math.max(p.y, q.y) };
      const found = [];
      for (const node of document.querySelectorAll('#pv-canvas :is(g.element[data-id], g.datum.own, g.dim.own, g.note.own, g.spot-mark, g.secmark, g.dtl.own)')) {
        const id = node.dataset.id ?? node.dataset.datum ?? node.dataset.dim ?? node.dataset.note ?? node.dataset.spot ?? node.dataset.section ?? node.dataset.detail;
        const r = node.getBoundingClientRect();
        const meets = r.left <= box.right && r.right >= box.left && r.top <= box.bottom && r.bottom >= box.top;
        if (meets && !own.includes(id)) found.push(id);
      }
      return found;
    },
    [a, b, mine],
  );
// A click at a point of the model, with a key held (Control adds, Shift takes away) or none.
const smClick = async (page, at, key) => {
  const [x, y] = await onScreen(page, ...at);
  if (key) await page.keyboard.down(key);
  await page.mouse.click(x, y);
  if (key) await page.keyboard.up(key);
};
// A box dragged from one point of the model to another, with a key held or none.
const smBox = async (page, from, to, key) => {
  const [ax, ay] = await onScreen(page, ...from);
  const [bx, by] = await onScreen(page, ...to);
  if (key) await page.keyboard.down(key);
  await page.mouse.move(ax, ay);
  await page.mouse.down();
  await page.mouse.move((ax + bx) / 2, (ay + by) / 2, { steps: 3 });
  await page.mouse.move(bx, by, { steps: 3 });
  await page.waitForSelector('#pv-canvas rect.sel-box', { state: 'attached' });
  await page.mouse.up();
  if (key) await page.keyboard.up(key);
};
// A wall's line as a page holds it, in millimetres from the model's origin: [x0, y0, x1, y1].
const smLine = (page, id) =>
  page.evaluate((wall) => {
    const el = window.spare.elements.get(wall)?.el;
    if (!el) return null;
    const mm = (text) => Number(String(text).split(':').pop()) / 6400;
    const { x, y } = el.placement;
    return [x + mm(el.recipe.args.start[0]), y + mm(el.recipe.args.start[1]), x + mm(el.recipe.args.end[0]), y + mm(el.recipe.args.end[1])];
  }, id);
const smLinesAre = async (want, what) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    for (const [id, line] of Object.entries(want)) {
      await page.waitForFunction(
        ([wall, w]) => {
          const el = window.spare.elements.get(wall)?.el;
          if (!el) return false;
          const mm = (text) => Number(String(text).split(':').pop()) / 6400;
          const { x, y } = el.placement;
          const got = [x + mm(el.recipe.args.start[0]), y + mm(el.recipe.args.start[1]), x + mm(el.recipe.args.end[0]), y + mm(el.recipe.args.end[1])];
          return got.every((v, i) => Math.abs(v - w[i]) < 0.01);
        },
        [id, line],
      ).catch(() => {});
      const got = await smLine(page, id);
      check(Boolean(got) && got.every((v, i) => Math.abs(v - line[i]) < 0.01), `${what}: ${name}'s page holds ${id} at ${JSON.stringify(got)}`);
    }
  }
};
const smGone = async (ids, gone, what) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    for (const id of ids) {
      const at = id === smGrid ? `#pv-canvas g.datum.own[data-datum="${id}"]` : `#pv-canvas g.element[data-id="${id}"]`;
      await page.waitForSelector(at, { state: gone ? 'detached' : 'attached' });
    }
    pass(`${what}, in ${name}'s plan`);
  }
};

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), smLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === smLevel.level), 'the select deck level is made');
await anna.evaluate(([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Select deck plan', level }), [smPlan, smLevel.level]);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === smPlan), "the select deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Select deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view, smPlan);
}
await anna.evaluate(
  ([walls, level]) => {
    for (const [element, [start, end]] of Object.entries(walls)) {
      window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start, end, height: '2700 mm' });
    }
  },
  [smWalls, smLevel.level],
);
await anna.evaluate((grid) => window.spare.edit('grid.create', { grid, name: 'SM', x0: '7600', y0: '-200', x1: '7600', y1: '-2200' }), smGrid);
for (const page of [anna, ben]) {
  for (const id of Object.keys(smWalls)) await page.waitForSelector(`#pv-canvas g.element[data-id="${id}"]`, { state: 'attached' });
  await page.waitForSelector(`#pv-canvas g.datum.own[data-datum="${smGrid}"]`, { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
// The server's drawing of the plan, with this section's walls in it, under Anna's live elements: while it
// is there a wall draws no fill or outline of its own (connect.css, `.dw.drawn`). A server built without
// the geometry kernel cannot draw a plan and answers so; then the walls draw their own.
await anna.waitForFunction((ids) => {
  const drawn = window.spare.drawn;
  if (!drawn || drawn.view !== window.spare.openView) return false;
  return Boolean(drawn.error) || ids.every((id) => document.querySelector(`#pv-canvas svg.drawn g.drawn [data-element="${id}"]`));
}, Object.keys(smWalls));
const smDrawn = await anna.evaluate(() => window.spare.drawn.error ?? null);
pass(smDrawn === null ? "the server's drawing of the select deck's plan is under Anna's live elements" : `the server cannot draw the plan here (${smDrawn}): the walls draw their own`);
const smOn = {};
for (const [id, [[x0, y0], [x1, y1]]] of Object.entries(smWalls)) {
  const [mx, my] = [(Number(x0) + Number(x1)) / 2, (Number(y0) + Number(y1)) / 2];
  smOn[id] = await smWhere(anna, id, [[mx, my], [mx, my + 50], [mx, my - 50], [mx + 50, my], [mx - 50, my], [mx, my + 100], [mx, my - 100]]);
}
smOn[smGrid] = await smWhere(anna, smGrid, [[7600, -1200], [7600, -1000], [7600, -1400], [7600, -800], [7600, -1600]]);
check(Object.values(smOn).every(Boolean), `a press reaches each wall and the grid line in Anna's plan (${JSON.stringify(smOn)})`);

// Clicks: one, then Ctrl adds, then Shift takes away.
await smClick(anna, smOn['W-sa']);
await smWaitChosen(anna, ['W-sa'], 'a plain click chooses one wall');
await smClick(anna, smOn['W-sc'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sc'], 'Ctrl and a click adds a second wall');
await smClick(anna, smOn[smGrid], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sc', smGrid], 'Ctrl and a click adds the grid line, whose tool registers its mark');
await anna.waitForSelector('#pv-side [data-selection-count="3"]');
const smRows = await anna.locator('#pv-side table[data-selection] tr').evaluateAll((rows) => rows.map((r) => `${r.dataset.selectionKind} ${r.querySelector('td').textContent}`));
check(smRows.join(', ') === 'grid 1, wall 2', `the palette counts what is chosen by kind (${smRows.join(', ')})`);
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas .sel-many').length === 3);
pass('each of the three is marked in her plan');
check((await anna.locator('#ribbon [role="tab"]', { hasText: 'Multi-select' }).count()) === 1, 'the ribbon shows one Multi-select tab');
check((await smChosen(ben)).length === 0, "Ben's page chooses nothing of Anna's");
await shot(anna, 'anna-select-many');
await smClick(anna, smOn['W-sa'], 'Shift');
await smWaitChosen(anna, ['W-sc', smGrid], 'Shift and a click takes the first wall away');
await smClick(anna, smOn['W-sb'], 'Shift');
await smWaitChosen(anna, ['W-sc', smGrid], 'Shift and a click on a wall not chosen changes nothing');

// Boxes: first a click on empty paper lets go of everything.
const smEmpty = await smWhere(anna, null, [[5000, -1200], [4500, -1200], [5000, -800], [4000, -1500], [5500, -1500]]);
check(smEmpty !== null, `a press at ${JSON.stringify(smEmpty)} reaches nothing drawn`);
await smClick(anna, smEmpty);
await smWaitChosen(anna, [], 'a click on empty paper chooses nothing');
const smWindow = [[8300, -2100], [12100, 1400]];
const smInWindow = await smOthers(anna, ...smWindow, smMine);
check(smInWindow.length === 0, `nothing of the sections before is drawn where the boxes go (${smInWindow.join(', ') || 'nothing'})`);
await smBox(anna, smWindow[0], smWindow[1]);
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'a box left to right (a window) chooses the two walls wholly inside it');
// The same rectangle, but only part of the upright wall: inside it, nothing whole; crossing it, the wall.
const smAcross = [[8500, 3200], [9500, 4200]];
const smInAcross = await smOthers(anna, ...smAcross, smMine);
check(smInAcross.length === 0, `nothing else is drawn across the upright wall (${smInAcross.join(', ') || 'nothing'})`);
await smBox(anna, smAcross[0], smAcross[1]);
await smWaitChosen(anna, [], 'a window over part of the upright wall chooses nothing: no wall is wholly inside it');
await smBox(anna, smAcross[1], smAcross[0]);
await smWaitChosen(anna, ['W-sc'], 'the same box right to left (a crossing) chooses the wall it touches');
// The slanted wall's bounds run from 0.5 m to 2.3 m across and from -2 m to -0.4 m down; their corner
// at 2.1 m, -1.8 m is empty, 0.7 m and more from the wall's line.
const smCorner = [[2250, -1950], [1950, -1650]];
const smOnLine = [[1600, -1400], [1200, -1000]];
const smInCorner = await smOthers(anna, ...smCorner, smMine);
check(smInCorner.length === 0, `nothing else is drawn in the slanted wall's corner (${smInCorner.join(', ') || 'nothing'})`);
await smBox(anna, smCorner[0], smCorner[1]);
await smWaitChosen(anna, [], "a crossing in the empty corner of the slanted wall's bounds chooses nothing: what is drawn counts, not its bounds");
await smBox(anna, smOnLine[0], smOnLine[1]);
await smWaitChosen(anna, ['W-sd'], 'a crossing across its line chooses it');
await smBox(anna, smAcross[1], smAcross[0], 'Control');
await smWaitChosen(anna, ['W-sc', 'W-sd'], 'with Ctrl a box adds to what is chosen');
// Over the server's drawing a wall draws no outline of its own, so each wall chosen shows its outline
// in the selection's colour: the glow round a mark that draws nothing would show nothing.
const smShown = await anna.evaluate(() =>
  ['W-sc', 'W-sd'].map((id) => getComputedStyle(document.querySelector(`#pv-canvas g.element[data-id="${id}"] .body`)).stroke),
);
check(
  smShown.every((stroke) => !/^(none|transparent|rgba\([^)]*,\s*0\))$/.test(stroke)),
  `each wall chosen shows its outline over the server's drawing (${smShown.join('; ')})`,
);
await smBox(anna, smOnLine[0], smOnLine[1], 'Shift');
await smWaitChosen(anna, ['W-sc'], 'with Shift a box takes away');

// The Move tool moves all three chosen walls in one entry; one undo takes them back.
await smBox(anna, smWindow[0], smWindow[1]);
await smClick(anna, smOn['W-sc'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb', 'W-sc'], 'a window and a Ctrl click choose three walls');
const smMoveButton = () => anna.locator('#ribbon [data-act="dtool"][data-a="architecture:move"]').filter({ visible: true }).first();
if (!(await smMoveButton().count())) await anna.locator('#ribbon [role="tab"]', { hasText: 'Multi-select' }).first().click();
await smMoveButton().click();
await anna.waitForSelector('#pv-side [data-modify-tool="move"] [data-modify-count="3"]');
pass("the Move tool's panel says three are chosen");
await anna.locator('#pv-side [data-key="modify-distance"]').fill('1000 mm');
await anna.locator('#pv-side [data-key="modify-angle"]').fill('90');
await anna.click('#pv-side [data-act="stackmodifyapply"]');
const smMoved = {
  'W-sa': [8700, -2700, 11700, -2700],
  'W-sb': [8700, 0, 11700, 0],
  'W-sc': [9000, 1200, 9000, 4000],
};
await smLinesAre(smMoved, 'the three walls moved 1 m up the plan');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'modify.move');
pass('her next undo is the move of all three: one entry of the log');
await anna.evaluate(() => ACT.stackundo());
const smBack = {
  'W-sa': [8700, -1700, 11700, -1700],
  'W-sb': [8700, 1000, 11700, 1000],
  'W-sc': [9000, 2200, 9000, 5000],
};
await smLinesAre(smBack, 'one undo takes all three back');

// Delete: the three walls in one entry; one undo brings all three back.
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await smBox(anna, smWindow[0], smWindow[1]);
await smClick(anna, smOn['W-sc'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb', 'W-sc'], 'the three walls chosen again');
await anna.keyboard.press('Delete');
await smGone(['W-sa', 'W-sb', 'W-sc'], true, 'Delete takes the three walls away');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'modify.delete');
pass('her next undo is the delete of all three: one entry of the log');
await smWaitChosen(anna, [], 'what was deleted is no longer chosen');
await anna.evaluate(() => ACT.stackundo());
await smGone(['W-sa', 'W-sb', 'W-sc'], false, 'one undo brings all three back');
await smLinesAre(smBack, 'each where it was');

// The slanted wall and the grid line, each deleted by its own kind's command, in one step.
await smClick(anna, smOn['W-sd']);
await smClick(anna, smOn[smGrid], 'Control');
await smWaitChosen(anna, ['W-sd', smGrid], 'the slanted wall and the grid line chosen');
await anna.click('#pv-side [data-act="stackdeletemany"]');
await smGone(['W-sd', smGrid], true, "the palette's Delete takes the wall and the grid line away");
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'modify.delete');
await anna.evaluate(() => ACT.stackundo());
await smGone(['W-sd', smGrid], false, 'one undo brings both back');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the selections, matches the server's`);
}
