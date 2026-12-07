console.log("\n   The wall tool's tab and options bar");
// Covers: app/core/options-bar.js app/core/ribbon.js app/core/frame.js app/core/registry.js
//   app/tools/architecture/wall.js app/tools/architecture/wall-draw.js app/tools/architecture/wall-shapes.js
//   app/tools/modify/common.js app/tools/modify/move.js app/tools/modify/copy.js app/tools/modify/rotate.js
//   app/tools/modify/mirror.js app/tools/modify/array.js app/tools/index.js app/connect.css
//   crates/construct-api/src/cloud/walls.rs
// The wall tool as construct-standard 02, part B has it (plan job 25.28), on a deck of its own with
// its own plan. Taken up, the ribbon shows its tab, "Modify | Place Wall": the Modify tab's panels,
// then its Draw panel. The options bar under the ribbon starts with that name and holds Height or
// Depth, the top, the height, the location line (the server's list), Chain (ticked), Offset, Radius
// (unticked, its box greyed) and the join status; the palette starts with the type selector and
// Edit type. The first point picked greys the level's options until the chain ends. Anna draws a
// chain of two walls on the exterior finish face (one wall's end the next one's start), a
// rectangle, a pentagon, a circle, a wall down from the deck (Depth, 3000 mm) with joins
// disallowed, a chain rounded at its corner (Radius 500), a tangent end arc and a centre-ends arc;
// Edit type opens the wall types. Another tool, the floor, has a tab of the same frame, and a wall
// selected names the options bar "Modify | Walls". The ribbon still runs only real commands.
const wtLevel = { level: 'WT-L', name: 'Tool deck', elevation: '50000 mm' };
const wtPlan = 'VP-wt';
await anna.evaluate((args) => window.spare.edit('level.create', args), wtLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === wtLevel.level), 'the tool deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Tool deck plan', level }),
  [wtPlan, wtLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === wtPlan), "the tool deck's plan is made");
await anna.click('#browser [data-act="stackview"]:has(span:text-is("Tool deck plan"))');
await anna.waitForFunction((view) => window.spare.openView === view && Boolean(document.querySelector('#pv-canvas svg')), wtPlan);
// The plan is the deck's once the page holds the deck's elements and draws no other: the plan before
// it stays drawn until they come.
await anna.waitForFunction(
  (level) => window.spare.level === level && [...document.querySelectorAll('#pv-canvas g.element[data-id]')].every((g) => window.spare.elements.has(g.dataset.id)),
  wtLevel.level,
);
// The places Anna picks are empty in her plan: no element, grid or mark is under any of them.
const wtPoints = [
  [1000, 1000], [4000, 1000], [4000, 3000], [5000, 1000], [8000, 3000], [10500, 2000], [11500, 2000],
  [2500, 6000], [4500, 6000], [7000, 6000], [8500, 6000], [1000, 8500], [4000, 8500], [6000, 8500],
  [6000, 9500], [8000, 8500], [9500, 8500], [12000, 5000], [12000, 8000], [11000, 9000], [9500, 7000],
];
const wtTaken = await anna.evaluate((points) => {
  const svg = document.querySelector('#pv-canvas svg');
  // Each place taken, with what is there: its tag, class and the ID of the element it is part of.
  return points.flatMap(([x, y]) => {
    const point = svg.createSVGPoint();
    point.x = x;
    point.y = y;
    const at = point.matrixTransform(svg.getScreenCTM());
    const hit = document.elementFromPoint(at.x, at.y);
    if (hit && svg.contains(hit) && !hit.closest('g.element, g.datum, g.dim, g.spot-mark')) return [];
    const what = hit ? `${hit.localName}.${String(hit.className?.baseVal ?? hit.className)}${hit.closest('[data-id]') ? ` in ${hit.closest('[data-id]').dataset.id}` : ''}` : 'nothing';
    return [[x, y, what]];
  });
}, wtPoints);
check(wtTaken.length === 0, `every place Anna picks on the tool deck is empty and in view (${JSON.stringify(wtTaken)})`);
const wtWalls = () => anna.evaluate(() => [...window.spare.elements.values()].filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op)).map((p) => p.el.id));
// The walls made since `known`, once there are `count`: a shape's walls come as one edit each, and
// those that meet are joined, so this waits up to 30 s and says how many came if they did not all.
const wtNew = async (known, count, what) => {
  const fresh = () => anna.evaluate((before) => [...window.spare.elements.values()].filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op) && !before.includes(p.el.id)).map((p) => p.el.id), known);
  const came = await anna
    .waitForFunction(
      ([before, n]) => [...window.spare.elements.values()].filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op) && !before.includes(p.el.id)).length === n,
      [known, count],
      { timeout: 30000 },
    )
    .then(() => true, () => false);
  const ids = await fresh();
  if (!came) throw new Error(`FAILED: ${what}: ${count} new walls (${ids.length} came: ${ids.join(', ')}; the page says ${await anna.evaluate(() => document.querySelector('#pv-side .note.bad, #toast-m')?.textContent ?? 'nothing')})`);
  return anna.evaluate((list) => list.map((id) => {
    const piece = window.spare.elements.get(id);
    return { id, op: piece.el.recipe.op, args: piece.el.recipe.args, props: piece.el.props, bounds: piece.shape?.bounds ?? null };
  }), ids);
};
const wtTool = async () => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend && Boolean(document.querySelector('#optbar [data-key="wall-chain"]')));
  // The top picked in an earlier section is kept while the page is open: on this deck, the highest
  // level, a level below would put the top under the base.
  await wallTopAsBefore(anna);
};
const wtWay = async (way) => {
  await anna.click(`#ribbon [data-rb-body="tool"] [data-act="stackwallway"][data-a="${way}"]`);
  await anna.waitForFunction((w) => window.spare.wallTool.shape === w, way);
};
const wtClicks = async (points) => {
  for (const point of points) await clickModel(anna, ...point);
};
const wtBar = (key) => anna.locator(`#optbar [data-key="${key}"]`);

// 1. The tab and the options bar.
await wtTool();
const wtTab = await anna.evaluate(() => {
  const tab = RB.cfg.contextual.find((t) => t.id === 'tool');
  return tab && { group: tab.group, label: tab.label, panels: tab.panels.map((p) => p.label), select: tab.panels.find((p) => p.label === 'Select')?.items.map((i) => i.label), draw: tab.panels.find((p) => p.label === 'Draw')?.items.flatMap((i) => i.stack ?? [i]).map((i) => i.label) };
});
check(
  wtTab?.group === 'Modify' && wtTab.label === 'Place Wall' && wtTab.panels[0] === 'Select' && wtTab.panels.includes('Modify') && wtTab.panels.at(-2) === 'Draw' && (await anna.locator('#ribbon [data-rb-body="tool"]:not([hidden])').count()) === 1,
  `taken up, the wall tool shows its tab, Modify | Place Wall: the Modify tab's panels, then Draw and Placement (${JSON.stringify(wtTab)})`,
);
check(wtTab.select?.join() === 'Modify', `its Select panel holds only Modify, which puts the tool down (${wtTab.select})`);
check(
  wtTab.draw.join(', ') === 'Line, Rectangle, Inscribed polygon, Circumscribed polygon, Circle, Start-end-radius arc, Centre-ends arc, Tangent end arc',
  `its Draw panel holds the ways the page draws a wall (${wtTab.draw.join(', ')})`,
);
const wtLines = (await asAnna('wall-types')).location_lines;
const wtBarSays = await anna.evaluate(() => {
  const bar = document.querySelector('#optbar');
  const value = (key) => {
    const control = bar.querySelector(`[data-key="${key}"]`);
    if (!control) return null;
    return { value: control.type === 'checkbox' ? control.checked : control.value, disabled: control.disabled, options: control.options ? [...control.options].map((o) => o.value) : undefined };
  };
  return {
    tab: bar.querySelector('[data-optbar-tab]')?.textContent,
    order: [...bar.querySelectorAll('[data-key]')].map((c) => c.dataset.key),
    direction: value('wall-direction'),
    top: value('wall-top'),
    height: value('wall-height'),
    line: value('wall-line'),
    chain: value('wall-chain'),
    offset: value('wall-offset'),
    radiusOn: value('wall-radius-on'),
    radius: value('wall-radius'),
    join: value('wall-join'),
  };
});
check(wtBarSays.tab === 'Modify | Place Wall', `the options bar starts with the tab's name (${wtBarSays.tab})`);
check(
  wtBarSays.order.join() === 'wall-direction,wall-top,wall-height,wall-line,wall-chain,wall-offset,wall-radius-on,wall-radius,wall-join',
  `and holds, left to right, Height or Depth, the top, the height, the location line, Chain, Offset, Radius and the join status (${wtBarSays.order.join()})`,
);
check(
  wtBarSays.direction.value === 'height' && wtBarSays.direction.options.join() === 'height,depth' && wtBarSays.top.options.includes('') && wtBarSays.chain.value === true && wtBarSays.radiusOn.value === false && wtBarSays.radius.disabled && wtBarSays.join.value === 'allow' && wtBarSays.join.options.join() === 'allow,disallow',
  `Height, Chain ticked, Radius unticked with its box greyed, joins allowed (${JSON.stringify(wtBarSays)})`,
);
check(
  wtBarSays.line.value === 'wall-centre' && wtBarSays.line.options.join() === wtLines.map((l) => l.key).join() && wtLines.length === 6,
  `the location lines are the server's six, the wall centreline chosen (${wtBarSays.line.options.join()})`,
);
check(
  (await anna.locator('#pv-side .typesel select[data-key="wall-type"]').count()) === 1 && (await anna.locator('#pv-side [data-act="stackwalledittype"]').count()) === 1,
  'the palette starts with the type selector, and Edit type beside it',
);
// The pointer off the ribbon, so no tooltip covers the options bar in the picture.
await anna.mouse.move(5, 5);
await shot(anna, 'anna-wall-tool-tab');
check((await anna.evaluate(() => window.spare.ribbonUnbacked())).length === 0, 'with the wall tool up, every entry of its tab runs something real');

// 2. Edit type opens the wall types.
await anna.click('#pv-side [data-act="stackwalledittype"]');
await anna.waitForFunction(() => window.spare.manage?.which === 'types' && Boolean(document.querySelector('#stack-manage')));
const wtTypesOn = await anna.evaluate(() => window.spare.manage.category);
check(wtTypesOn === (await asAnna('wall-types')).category, `Edit type opens the Types dialog on the walls category (${wtTypesOn})`);
await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
await anna.waitForSelector('#dlg', { state: 'hidden' });

// 3. A chain of two walls on the exterior finish face; the first point greys the level's options.
let wtKnown = await wtWalls();
await wtBar('wall-line').selectOption('exterior-finish-face');
await clickModel(anna, 1000, 1000);
await anna.waitForFunction(() => document.querySelector('#optbar [data-key="wall-line"]')?.disabled);
const wtGreyed = await anna.evaluate(() => ['wall-direction', 'wall-top', 'wall-height', 'wall-line'].map((key) => document.querySelector(`#optbar [data-key="${key}"]`).disabled));
check(
  wtGreyed.every(Boolean) && (await anna.locator('#pv-side select[data-key="wall-type"]').isDisabled()),
  `once the start point is picked, Height or Depth, the top, the height, the location line and the type grey out (${wtGreyed})`,
);
await wtClicks([[4000, 1000], [4000, 3000]]);
const wtChain = await wtNew(wtKnown, 2, 'the chain');
const wtLinked = wtChain.some((a) => wtChain.some((b) => a !== b && JSON.stringify(a.args.start) === JSON.stringify(b.args.end)));
check(wtLinked, `with Chain ticked, the second wall starts where the first ends (${JSON.stringify(wtChain.map((w) => [w.args.start, w.args.end]))})`);
// A wall's own location line is in its props as the parameter's stored choice, which names the key.
const wtOnFace = wtChain.map((w) => Object.values(w.props).filter((v) => String(v).includes('finish-face') || String(v).includes('centre')));
check(
  wtOnFace.every((found) => found.some((v) => String(v).includes('exterior-finish-face'))),
  `both are on the exterior finish face, the location line chosen on the options bar (${JSON.stringify(wtOnFace)})`,
);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await shot(anna, 'anna-wall-chain');

// 4. A rectangle, a pentagon and a circle.
await wtTool();
await wtBar('wall-line').selectOption('wall-centre');
wtKnown = await wtWalls();
await wtWay('rect');
await wtClicks([[5000, 1000], [8000, 3000]]);
const wtRect = await wtNew(wtKnown, 4, 'the rectangle');
const wtEnds = new Set(wtRect.map((w) => JSON.stringify(w.args.end)));
check(wtRect.every((w) => wtEnds.has(JSON.stringify(w.args.start))), 'the rectangle is four walls, each starting where another ends');
wtKnown = await wtWalls();
await wtWay('inscribed');
await wtBar('wall-sides').fill('5');
await wtBar('wall-sides').press('Enter');
await anna.waitForFunction(() => window.spare.wallTool.sides === 5);
await wtClicks([[10500, 2000], [11500, 2000]]);
const wtPentagon = await wtNew(wtKnown, 5, 'the pentagon');
check(wtPentagon.every((w) => w.op === 'wall.layered'), 'an inscribed polygon of five sides is five walls');
wtKnown = await wtWalls();
await wtWay('circle');
await wtClicks([[2500, 6000], [4500, 6000]]);
const wtCircle = await wtNew(wtKnown, 2, 'the circle');
check(wtCircle.every((w) => w.op === 'wall.arc'), 'a circle is two curved walls');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await shot(anna, 'anna-wall-shapes');

// 5. Down from the deck, Depth 3000, with joins disallowed.
await wtTool();
await wtWay('line');
await wtBar('wall-direction').selectOption('depth');
await anna.waitForFunction(() => document.querySelector('#optbar [data-key="wall-top"]')?.value === '');
await wtBar('wall-height').fill('3000 mm');
await wtBar('wall-height').press('Enter');
await wtBar('wall-join').selectOption('disallow');
wtKnown = await wtWalls();
await wtClicks([[7000, 6000], [8500, 6000]]);
const [wtDown] = await wtNew(wtKnown, 1, 'the wall down from the deck');
await anna.waitForFunction((id) => Boolean(window.spare.elements.get(id)?.shape?.bounds), wtDown.id);
const wtDownBounds = await anna.evaluate((id) => window.spare.elements.get(id).shape.bounds, wtDown.id);
// Its ties (construct-levels' props): base and top both on the deck, the base 3000 mm below it.
const wtTies = ['@level', '@level.offset', '@top.level', '@top.offset'].map((key) => wtDown.props[key] ?? null);
const wtMm = (stored) => Number(String(stored).split(':').pop()) / 6400;
check(
  wtTies[0] === wtLevel.level && wtTies[2] === wtLevel.level && wtMm(wtTies[1]) === -3000 && Math.abs(wtDownBounds.max[2] - wtDownBounds.min[2] - 3000) < 1,
  `Depth draws it 3000 mm down from the deck: its top on the deck, its base on the deck 3000 mm below, 3000 mm tall (${JSON.stringify(wtTies)}, ${JSON.stringify(wtDownBounds)})`,
);
check(JSON.stringify(wtDown.args.joining?.disallow) === '["start","end"]', `its joins are disallowed at both ends (${JSON.stringify(wtDown.args.joining)})`);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 6. A chain rounded at its corner, then a tangent end arc from its end.
await wtTool();
await wtBar('wall-direction').selectOption('height');
await wtBar('wall-join').selectOption('allow');
await wtBar('wall-radius-on').setChecked(true);
await anna.waitForSelector('#optbar [data-key="wall-radius"]:not([disabled])');
await wtBar('wall-radius').fill('500 mm');
await wtBar('wall-radius').press('Enter');
wtKnown = await wtWalls();
await wtClicks([[1000, 8500], [4000, 8500], [4000, 9500]]);
// The second wall is kept back, dashed, until the chain ends. It runs along y, so its box has no
// width and is never "visible" to the browser's test: it is waited for once it is in the drawing.
await anna.waitForSelector('#pv-canvas [data-wall-held]', { state: 'attached' });
const wtRoundedSoFar = await wtNew(wtKnown, 2, 'the corner rounded');
check(wtRoundedSoFar.filter((w) => w.op === 'wall.arc').length === 1, 'Radius rounds the corner with a curved wall, and keeps the next wall back, drawn dashed');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await wtNew(wtKnown, 3, 'the chain ended, the wall kept back is drawn');
await wtTool();
await wtBar('wall-radius-on').setChecked(false);
wtKnown = await wtWalls();
await wtClicks([[6000, 8500], [8000, 8500]]);
await wtNew(wtKnown, 1, 'a straight wall to start from');
await wtWay('tangent');
await clickModel(anna, 9500, 7000);
const wtTangent = await wtNew(wtKnown, 2, 'the tangent end arc');
check(wtTangent.some((w) => w.op === 'wall.arc'), 'a tangent end arc runs on from the end of the wall before it');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 7. A centre-ends arc.
await wtTool();
await wtWay('centre');
wtKnown = await wtWalls();
await wtClicks([[11000, 9000], [12000, 8000], [12000, 5000]]);
const [wtCentre] = await wtNew(wtKnown, 1, 'the centre-ends arc');
check(wtCentre.op === 'wall.arc', 'a centre-ends arc is a curved wall round the point picked first');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await shot(anna, 'anna-wall-arcs');

// 8. The same frame for another tool, and for a selection.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await anna.waitForFunction(() => S.tool === 'floor');
const wtFloor = await anna.evaluate(() => ({ tab: RB.cfg.contextual.find((t) => t.id === 'tool')?.label, first: RB.cfg.contextual.find((t) => t.id === 'tool')?.panels[0]?.label, bar: document.querySelector('#optbar [data-optbar-tab]')?.textContent }));
check(wtFloor.tab === 'Place Floor' && wtFloor.first === 'Select' && wtFloor.bar === 'Modify | Place Floor', `the floor tool's tab is of the same frame (${JSON.stringify(wtFloor)})`);
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.evaluate((id) => select(id), wtDown.id);
await anna.waitForFunction(() => document.querySelector('#optbar [data-optbar-tab]')?.textContent === 'Modify | Walls');
pass('a wall selected, the options bar is named Modify | Walls');
await anna.evaluate(() => select(null));
// The walls drawn on the tool deck are taken away again, each by the page's own Delete, so the
// sections after this one see the model as it was (the 3D view's sections look round the model).
const wtDrawn = await anna.evaluate((level) => [...window.spare.elements.values()].filter((p) => p.el.kind === 'wall' && (p.el.props['@level'] === level || p.el.props['@top.level'] === level)).map((p) => p.el.id), wtLevel.level);
for (const id of wtDrawn) {
  await anna.evaluate((one) => select(one), id);
  await anna.waitForFunction((one) => S.sel === one, id);
  await anna.evaluate(() => ACT.stackdelete());
  await anna.waitForFunction((one) => !window.spare.elements.has(one), id, { timeout: 30000 });
}
pass(`the ${wtDrawn.length} walls drawn on the tool deck are deleted again`);
// Put back as it was: the line, Chain and a centreline.
await anna.evaluate(() => Object.assign(window.spare.wallTool, { shape: 'line', line: 'wall-centre', chain: true, direction: 'height', top: '', height: '8000 mm', radiusOn: false, allow: true }));

