console.log('\n   Trim/Extend and Split');
// Covers: app/tools/modify/trim.js app/tools/modify/common.js app/tools/modify/lines.js
//   crates/construct-api/src/cloud/trimming.rs crates/construct-modify/
// The Modify tab's trim and split tools as construct-standard 08 has them (plan job 25.7), on the
// tool deck of the wall section, in its plan. The Modify panel holds Trim/Extend to Corner,
// Single and Multiple, Split Element and Split with Gap; TR and SL start the first and the fourth.
// To Corner: two walls that do not meet run to their corner. Two parallel walls are refused in the
// server's words, in the tool's panel. Single: a wall runs to a boundary wall's line. Multiple:
// two walls run to one boundary, which stays. Split: a wall is cut in two where it is clicked, the
// new piece from the cut to the old end; the page's Undo makes it one wall again. Delete Inner
// Segment, on Split's own tab: two clicks cut away the part between. Split with Gap: a 25 mm gap
// centred on the click, joins disallowed at the gap. Each tool stays on after each pick. The ribbon
// runs only real commands with each tool up. The walls are deleted again at the end.
const tsPlan = 'VP-wt';
const tsLevel = 'WT-L';
await anna.click('#browser [data-act="stackview"]:has(span:text-is("Tool deck plan"))');
await anna.waitForFunction((view) => window.spare.openView === view && Boolean(document.querySelector('#pv-canvas svg')), tsPlan);
// The plan is the deck's once the page holds the deck's elements and draws no other.
await anna.waitForFunction(
  (level) => window.spare.level === level && [...document.querySelectorAll('#pv-canvas g.element[data-id]')].every((g) => window.spare.elements.has(g.dataset.id)),
  tsLevel,
);
// The places Anna clicks, each on its wall, chosen before the walls are drawn where nothing of the
// plan is drawn (the grids and marks of other sections are in every plan): each as wanted, else
// the nearest free place along its wall, a quarter metre at a time, within the wall. The three
// walls that stand alone (s, m1, m2) may also be drawn a quarter metre either side of where they
// are wanted, where a grid runs along their line. What each cut leaves, and where those three
// run, are worked out from the places chosen.
const tsWant = {
  c1: [[2000, 1000], 0, [1200, 3800]],
  c2: [[5000, 3000], 1, [2200, 3800]],
  m1: [[7000, 3000], 0, [6700, 7800]],
  m2: [[7000, 4000], 0, [6700, 7800]],
  b: [[9500, 2500], 1, [1700, 4800]],
  s: [[7000, 2000], 0, [6700, 7800]],
  p: [[4000, 6000], 0, [1500, 6500]],
  i1: [[9000, 6000], 0, [8500, 9500]],
  i2: [[11000, 6000], 0, [10500, 11500]],
  g: [[4000, 8000], 0, [1500, 6500]],
};
const tsAt = await anna.evaluate((want) => {
  const svg = document.querySelector('#pv-canvas svg');
  const free = ([x, y]) => {
    const point = svg.createSVGPoint();
    point.x = x;
    point.y = y;
    const at = point.matrixTransform(svg.getScreenCTM());
    const hit = document.elementFromPoint(at.x, at.y);
    return Boolean(hit) && svg.contains(hit) && !hit.closest('g.element, g.datum, g.dim, g.spot-mark, [data-datum], text');
  };
  const chosen = {};
  for (const [name, [at, axis, [low, high]]] of Object.entries(want)) {
    const sideways = ['s', 'm1', 'm2'].includes(name) ? [0, 250, -250] : [0];
    for (const side of sideways) {
      for (const step of [0, 250, -250, 500, -500, 750, -750, 1000, -1000]) {
        const place = [...at];
        place[axis] += step;
        place[1 - axis] += side;
        if (place[axis] >= low && place[axis] <= high && free(place)) {
          chosen[name] = place;
          break;
        }
      }
      if (chosen[name]) break;
    }
  }
  return chosen;
}, tsWant);
check(Object.keys(tsWant).every((name) => tsAt[name]), `every place Anna clicks is free of anything drawn, on its wall (${JSON.stringify(tsAt)})`);
// The walls, each drawn on its centreline, of the seed's Concrete 200 type, 3000 mm high.
const tsWalls = {
  'W-tsc1': [[1000, 1000], [4000, 1000]],
  'W-tsc2': [[5000, 2000], [5000, 4000]],
  'W-tsb': [[9500, 1500], [9500, 5000]],
  'W-tss': [[6500, tsAt.s[1]], [8000, tsAt.s[1]]],
  'W-tsm1': [[6500, tsAt.m1[1]], [8000, tsAt.m1[1]]],
  'W-tsm2': [[6500, tsAt.m2[1]], [8000, tsAt.m2[1]]],
  'W-tsp': [[1000, 6000], [7000, 6000]],
  'W-tsi': [[8000, 6000], [12000, 6000]],
  'W-tsg': [[1000, 8000], [7000, 8000]],
};
await anna.evaluate(
  ([walls, level]) => {
    for (const [element, [start, end]] of Object.entries(walls)) {
      window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', start: start.map((v) => `${v} mm`), end: end.map((v) => `${v} mm`), level, height: '3000 mm' });
    }
  },
  [tsWalls, tsLevel],
);
const tsStand = await anna
  .waitForFunction(
    (ids) => ids.every((id) => window.spare.elements.get(id)?.fill?.recipe?.args?.layers) && window.spare.pending.length === 0,
    Object.keys(tsWalls),
    { timeout: 30000 },
  )
  .then(() => true, () => false);
const tsCame = await anna.evaluate((ids) => ids.filter((id) => window.spare.elements.has(id)), Object.keys(tsWalls));
check(tsStand, `nine walls stand on the tool deck (${tsCame.length} came; the page says ${await anna.evaluate(() => document.querySelector('#toast-m')?.textContent || 'nothing')})`);
// A wall's ends as its record holds them, in millimetres.
const tsEnds = (id) =>
  anna.evaluate((w) => {
    const args = window.spare.elements.get(w)?.el.recipe.args;
    return args ? ['start', 'end'].map((end) => args[end].map((v) => Number(String(v).split(':').pop()) / 6400)) : null;
  }, id);
const tsSame = (got, want) => JSON.stringify(got) === JSON.stringify(want);
// Waits until wall `id` has the ends `want`, and says what it has if it never does.
const tsBecomes = async (id, want, what) => {
  const came = await anna
    .waitForFunction(
      ([w, ends]) => {
        const args = window.spare.elements.get(w)?.el.recipe.args;
        return Boolean(args) && JSON.stringify(['start', 'end'].map((end) => args[end].map((v) => Number(String(v).split(':').pop()) / 6400))) === JSON.stringify(ends);
      },
      [id, want],
      { timeout: 30000 },
    )
    .then(() => true, () => false);
  check(came, `${what} (${JSON.stringify(await tsEnds(id))}; the page says ${await anna.evaluate(() => document.querySelector('[data-problem="modify"]')?.textContent || 'nothing')})`);
};
const tsTool = async (tool) => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Modify' }).first().click();
  await anna.click(`#ribbon [data-rb-body="mod"] [data-act="dtool"][data-a="architecture:${tool}"]`);
  await anna.waitForFunction((t) => S.tool === t, tool);
};
const tsUnbacked = async (tool) => check((await anna.evaluate(() => window.spare.ribbonUnbacked())).length === 0, `with ${tool} up, every entry of the ribbon runs something real`);
// Where to click wall `id` for pick `name`, found when the click is made: the place chosen, else the
// nearest along the wall, a quarter metre at a time, within it, where the wall itself is what is
// under the pointer. A grid's bubble keeps its size on the screen, so what it covers in the model
// changes with the zoom: a place free when the walls were drawn need not be free now.
const tsOn = async (name, id) => {
  const [, axis, range] = tsWant[name];
  const found = await anna.evaluate(
    ([at, ax, [low, high], wall]) => {
      const svg = document.querySelector('#pv-canvas svg');
      const onWall = ([x, y]) => {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const on = point.matrixTransform(svg.getScreenCTM());
        const hit = document.elementFromPoint(on.x, on.y);
        return Boolean(hit) && hit.closest('[data-id]')?.dataset.id === wall && !hit.closest('text, .bub, [data-datum], g.datum, g.dim, g.spot-mark');
      };
      for (const step of [0, 250, -250, 500, -500, 750, -750, 1000, -1000]) {
        const place = [...at];
        place[ax] += step;
        if (place[ax] >= low && place[ax] <= high && onWall(place)) return place;
      }
      return null;
    },
    [tsAt[name], axis, range, id],
  );
  if (!found) throw new Error(`FAILED: a place on ${id} with nothing over it, near ${tsAt[name]}`);
  return found;
};
// A pick that the tool holds (a corner's first wall, a boundary, an inner segment's first point):
// clicked, then waited for in the tool's panel; if it never shows, what is under the click and what
// the page said.
const tsHeld = async (x, y) => {
  await clickModel(anna, x, y);
  const held = await anna.waitForSelector('#pv-side [data-trim-held]', { timeout: 30000 }).then(() => true, () => false);
  if (held) return;
  const [sx, sy] = await onScreen(anna, x, y);
  const said = await anna.evaluate(([px, py]) => {
    const hit = document.elementFromPoint(px, py);
    return { under: hit ? `${hit.localName}.${String(hit.className?.baseVal ?? hit.className)} in ${hit.closest('[data-id]')?.dataset.id ?? hit.closest('[id]')?.id ?? 'nothing'}` : 'nothing', tool: S.tool, pend: S.pend, toast: document.getElementById('toast-m')?.textContent ?? '', hint: document.getElementById('hint')?.textContent ?? '' };
  }, [sx, sy]);
  throw new Error(`FAILED: the tool holds the pick at ${x}, ${y} (${JSON.stringify(said)})`);
};

// 1. The buttons, and the letters.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Modify' }).first().click();
const tsButtons = await anna.evaluate(() =>
  [...document.querySelectorAll('#ribbon [data-rb-body="mod"] [data-act="dtool"]')].map((b) => b.dataset.a).filter((a) => /:(trim|trimone|trimmany|split|splitgap)$/.test(a)),
);
check(
  tsButtons.join() === 'architecture:trim,architecture:trimone,architecture:trimmany,architecture:split,architecture:splitgap',
  `the Modify tab's Modify panel holds Trim/Extend to Corner, Single and Multiple, Split Element and Split with Gap (${tsButtons})`,
);
await anna.mouse.move(5, 5);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.keyboard.type('TR');
await anna.waitForFunction(() => S.tool === 'trim');
pass('TR starts Trim/Extend to Corner');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await anna.keyboard.type('SL');
await anna.waitForFunction(() => S.tool === 'split');
pass('SL starts Split Element');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 2. To Corner: two walls that do not meet run to their corner, and the tool stays on.
await tsTool('trim');
await tsUnbacked('Trim/Extend to Corner');
await tsHeld(...(await tsOn('c1', 'W-tsc1')));
await clickModel(anna, ...(await tsOn('c2', 'W-tsc2')));
await tsBecomes('W-tsc1', [[1000, 1000], [5000, 1000]], 'To Corner runs the first wall on to the corner, 5000, 1000');
await tsBecomes('W-tsc2', [[5000, 1000], [5000, 4000]], 'and the second back to it, its part clicked kept');
check(await anna.evaluate(() => S.tool === 'trim' && !S.pend), 'the tool stays on, for the next pair');
await shot(anna, 'anna-trim-corner');
// Two parallel walls never meet: refused in the server's words, nothing changed.
await tsHeld(...(await tsOn('m1', 'W-tsm1')));
await clickModel(anna, ...(await tsOn('m2', 'W-tsm2')));
const tsRefused = await anna
  .waitForFunction(() => Boolean(document.querySelector('#pv-side [data-problem="modify"]')?.textContent), null, { timeout: 30000 })
  .then(() => true, () => false);
if (!tsRefused) {
  const said = await anna.evaluate(() => ({ problem: window.spare.problems?.get?.('modify') ?? null, held: S.pend, tool: S.tool, pending: window.spare.pending.length, toast: document.querySelector('#toast-m')?.textContent ?? '', panel: document.querySelector('#pv-side [data-modify-tool]')?.outerHTML?.slice(0, 300) ?? null }));
  throw new Error(`FAILED: two parallel walls are refused in the tool's panel (${JSON.stringify(said)}; ends ${JSON.stringify([await tsEnds('W-tsm1'), await tsEnds('W-tsm2')])})`);
}
const tsParallel = await anna.evaluate(() => document.querySelector('#pv-side [data-problem="modify"]').textContent);
check(tsSame(await tsEnds('W-tsm1'), tsWalls['W-tsm1']) && tsSame(await tsEnds('W-tsm2'), tsWalls['W-tsm2']), `two parallel walls are refused, in the server's words in the tool's panel, and stay as they were (${tsParallel})`);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 3. Single: a wall runs to the boundary wall's line.
await tsTool('trimone');
await tsUnbacked('Trim/Extend Single Element');
await tsHeld(...(await tsOn('b', 'W-tsb')));
await clickModel(anna, ...(await tsOn('s', 'W-tss')));
await tsBecomes('W-tss', [[6500, tsAt.s[1]], [9500, tsAt.s[1]]], 'Single runs the wall on to the boundary wall\'s line, 9500');
check(await anna.evaluate(() => S.tool === 'trimone' && !S.pend), 'the boundary is let go of, and the tool stays on for the next');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 4. Multiple: two walls run to one boundary, which stays.
await tsTool('trimmany');
await tsHeld(...(await tsOn('b', 'W-tsb')));
await clickModel(anna, ...(await tsOn('m1', 'W-tsm1')));
await tsBecomes('W-tsm1', [[6500, tsAt.m1[1]], [9500, tsAt.m1[1]]], 'Multiple runs the first wall to the boundary');
await clickModel(anna, ...(await tsOn('m2', 'W-tsm2')));
await tsBecomes('W-tsm2', [[6500, tsAt.m2[1]], [9500, tsAt.m2[1]]], 'and the second to the same boundary, which stays picked');
check(await anna.evaluate(() => S.tool === 'trimmany' && Boolean(S.pend)), 'the boundary stays picked until Esc');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'trimmany' && !S.pend);
pass('Esc lets go of the boundary first, and the tool stays on');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 5. Split Element: the wall cut at the click, the new piece from the cut; Undo makes it one again.
const tsBefore = await anna.evaluate(() => [...window.spare.elements.keys()]);
const tsNewWalls = () => anna.evaluate((before) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'wall' && !before.includes(p.el.id)).map((p) => p.el.id), tsBefore);
await tsTool('split');
const tsSplitTab = await anna.evaluate(() => {
  const tab = RB.cfg.contextual.find((t) => t.id === 'tool');
  return { label: tab?.label, last: tab?.panels.at(-1)?.label, items: tab?.panels.at(-1)?.items.map((i) => i.label) };
});
check(tsSplitTab.label === 'Split' && tsSplitTab.last === 'Adjustments' && tsSplitTab.items.join() === 'Delete Inner Segment', `Split's tab, Modify | Split, ends with Adjustments: Delete Inner Segment (${JSON.stringify(tsSplitTab)})`);
await tsUnbacked('Split Element');
const tsP = await tsOn('p', 'W-tsp');
await clickModel(anna, ...tsP);
await tsBecomes('W-tsp', [[1000, 6000], tsP], `Split cuts the wall where it is clicked, ${tsP[0]}, keeping its start side`);
const [tsPiece] = await until(tsNewWalls, (ids) => ids.length === 1, 'the new piece of the split wall is made');
check(tsSame(await tsEnds(tsPiece), [tsP, [7000, 6000]]), 'the new piece runs from the cut to the old end');
check(await anna.evaluate(() => S.tool === 'split'), 'and the tool stays on');
await anna.click('#qat [aria-label="Undo"]');
await tsBecomes('W-tsp', [[1000, 6000], [7000, 6000]], "the page's Undo makes it one wall again");
await anna.waitForFunction((id) => !window.spare.elements.has(id), tsPiece);
pass('and the new piece is gone');

// 6. Delete Inner Segment: two clicks on one wall cut away the part between them.
await anna.click('#ribbon [data-rb-body="tool"] [data-act="stacksplitinner"]');
await anna.waitForSelector('#ribbon [data-rb-body="tool"] [data-act="stacksplitinner"][aria-pressed="true"]');
const tsI1 = await tsOn('i1', 'W-tsi');
await tsHeld(...tsI1);
const tsI2 = await tsOn('i2', 'W-tsi');
await clickModel(anna, ...tsI2);
await tsBecomes('W-tsi', [[8000, 6000], tsI1], `Delete Inner Segment cuts away the part between the two clicks: the wall keeps 8000 to ${tsI1[0]}`);
const tsInner = await until(tsNewWalls, (ids) => ids.length === 1, 'the outer piece past the second click is made');
check(tsSame(await tsEnds(tsInner[0]), [tsI2, [12000, 6000]]), `and a new piece keeps ${tsI2[0]} to 12000`);
await anna.click('#ribbon [data-rb-body="tool"] [data-act="stacksplitinner"]');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 7. Split with Gap: a 25 mm gap centred on the click, joins disallowed at it.
await tsTool('splitgap');
check((await anna.locator('#optbar [data-key="modify-splitGap"]').inputValue()) === '25 mm', 'Split with Gap shows its Joint Gap on the options bar, 25 mm at first');
await tsUnbacked('Split with Gap');
const tsBeforeGap = await anna.evaluate(() => [...window.spare.elements.keys()]);
const tsG = await tsOn('g', 'W-tsg');
await clickModel(anna, ...tsG);
await tsBecomes('W-tsg', [[1000, 8000], [tsG[0] - 12.5, 8000]], `Split with Gap cuts the wall with a 25 mm gap centred on the click: the wall ends at ${tsG[0] - 12.5}`);
const [tsGapPiece] = await until(
  () => anna.evaluate((before) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'wall' && !before.includes(p.el.id)).map((p) => p.el.id), tsBeforeGap),
  (ids) => ids.length === 1,
  'the piece past the gap is made',
);
check(tsSame(await tsEnds(tsGapPiece), [[tsG[0] + 12.5, 8000], [7000, 8000]]), `and the new piece starts at ${tsG[0] + 12.5}`);
const tsGapJoins = await anna.evaluate(([a, b]) => [window.spare.elements.get(a).el.recipe.args.joining?.disallow, window.spare.elements.get(b).el.recipe.args.joining?.disallow], ['W-tsg', tsGapPiece]);
check(JSON.stringify(tsGapJoins) === '[["end"],["start"]]', `joins are disallowed at the gap's two ends (${JSON.stringify(tsGapJoins)})`);
await shot(anna, 'anna-split-gap');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// The walls drawn here are deleted again, by the page's own Delete.
// The boundary wall first: the walls trimmed to it end on its face, and a wall that runs through such
// a join changes when one ending on it goes (the page has been seen to rebuild it a step late, on
// the kernel); each wall that ends on it changes by its own end's join instead.
const tsDrawn = await anna.evaluate((level) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'wall' && p.el.props['@level'] === level).map((p) => p.el.id), tsLevel);
tsDrawn.sort((a, b) => (b === 'W-tsb') - (a === 'W-tsb'));
for (const id of tsDrawn) {
  await anna.evaluate((one) => select(one), id);
  await anna.waitForFunction((one) => S.sel === one, id);
  await anna.evaluate(() => ACT.stackdelete());
  await anna.waitForFunction((one) => !window.spare.elements.has(one), id, { timeout: 30000 });
}
pass(`the ${tsDrawn.length} walls of this section are deleted again`);
