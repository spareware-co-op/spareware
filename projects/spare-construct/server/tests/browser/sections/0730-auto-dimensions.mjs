console.log('\n   Auto dimensions');
// Covers: app/tools/annotate/auto-dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/architecture/dimension.js crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/hosting.rs
// Anna makes a level of her own (the auto deck, 40 m up, so its plan is clear ground whatever the
// sections before drew), its plan, a wall 6 m long on it and a 900 mm door whose centre is 3 m
// along it; both pages open that plan. She takes Auto Dimension from the Annotate tab's Dimension
// panel, picks the wall and clicks an empty place: the server makes one string along the wall,
// from its start through the door's centre to its end (3000 mm and 3000 mm, exactly), and both
// pages draw it with the server's values. With the door's edges asked for in the tool's options,
// the next string runs from the wall's start to each edge of the door and on to the wall's end.
// Her two undos take the strings away in both pages. With a second wall beside the first and two
// grid lines across both: a press on the door picks its wall; one wall by its reference line is
// refused, the server's words shown beside the tool and the pick kept; the two walls side by side,
// the openings with the grid lines ticked, and the grid lines alone each make their string. Last,
// with a column and a grid line at an angle across the first wall: a press on the column picks
// nothing and says why, and nothing is sent; a double click on an empty place makes one string and
// one entry of the log; and the note on what that string left out (the grid line at an angle) is
// shown in the tool's palette until the picks change or the tool is put down.
const adLevel = { level: 'AD-L', name: 'Auto deck', elevation: '40000 mm' };
const adPlan = 'VP-ad';
const adListed = async () => (await asAnna(`views/${adPlan}/dimensions`)).dimensions;
const adTexts = (page, id) => page.locator(`#pv-canvas g.dim[data-dim="${id}"] text.dimt[data-segment]`).allTextContents();
// Waits until the dimensions the page holds satisfy a test, written as the source of a function of
// the list (it is read in the page).
const adHeld = (page, source) =>
  page.waitForFunction((test) => {
    const held = window.spare.dimensions?.list;
    // eslint-disable-next-line no-eval
    return Array.isArray(held) && eval(test)(held);
  }, source);
// The first of `points` (model millimetres) where a press in the page's plan reaches what `wanted`
// says: an element by its ID, or (null) nothing drawn at all.
const adWhere = (page, wanted, points) =>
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
        const element = hit.closest('g.element')?.dataset.id ?? null;
        const drawn = hit.closest('g.element, g.datum, g.dim, g.spot-mark, g.auto-dim-pick');
        if (id ? element === id : !drawn) return [x, y];
      }
      return null;
    },
    [wanted, points],
  );

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), adLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === adLevel.level), 'the auto deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Auto deck plan', level }),
  [adPlan, adLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === adPlan), "the auto deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Auto deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view && Array.isArray(window.spare.dimensions?.list), adPlan);
}
check((await adListed()).length === 0, 'the auto deck plan holds no dimensions to begin with');
await anna.evaluate((level) => {
  window.spare.edit('wall.draw', { element: 'W-ad', type: 'wall-concrete-200', level, start: ['2000', '4000'], end: ['8000', '4000'], height: '2700 mm' });
}, adLevel.level);
await anna.waitForFunction(() => window.spare.elements.get('W-ad')?.shape?.names?.some((name) => name.role === 'exterior'));
// The door as the door tool places one: on the wall's exterior face, by the name the geometry gave
// it, its near edge 2550 mm along the wall from its start, so its centre is 3000 mm along.
await anna.evaluate(() => {
  const face = window.spare.elements.get('W-ad').shape.names.find((name) => name.role === 'exterior').name;
  const recipe = { owner: 'construct', schema: 1, op: 'door.single', op_version: 1, args: { width: 900, thickness: 200, height: 2100 } };
  window.spare.edit('hosted.place', { element: 'D-ad', kind: 'door', host: 'W-ad', face, along: '2550 mm', up: '0 mm', recipe });
});
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="D-ad"]', { state: 'attached' });
await anna.waitForFunction(() => window.spare.pending.length === 0);
const adOnWall = await adWhere(anna, 'W-ad', [[3000, 4000], [7000, 4000], [3500, 4000], [6500, 4000], [2500, 4000], [7500, 4000]]);
const adEmpty = [];
for (const y of [2500, 1500, 6000, 7000, 1000, 8000]) {
  const found = await adWhere(anna, null, [[5000, y], [4000, y], [6000, y], [3000, y], [7000, y]]);
  if (found) adEmpty.push(found);
}
check(adOnWall !== null && adEmpty.length >= 2, `a press at ${JSON.stringify(adOnWall)} reaches Anna's wall, and ${JSON.stringify(adEmpty.slice(0, 2))} reach nothing drawn`);

// The tool, from the Annotate tab's Dimension panel: the wall picked, then an empty place.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:auto-dim"]').click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
check(
  (await anna.locator('#pv-side select[data-key="auto-dim-what"]').inputValue()) === 'openings' &&
    (await anna.locator('#pv-side select[data-key="auto-dim-openings"]').inputValue()) === 'centres',
  "the tool's options begin with a wall's openings, by their centres",
);
await clickModel(anna, ...adOnWall);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check((await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad', "Anna picks her wall, and the tool's palette lists it");
await clickModel(anna, ...adEmpty[0]);
await adHeld(ben, '(l) => l.length === 1 && l[0].segments.length === 2');
const [adFirst] = await adListed();
check(
  adFirst.layout.kind === 'horizontal' &&
    adFirst.references.map((r) => `${r.feature} ${r.element}`).join(', ') === 'wall.end.start W-ad, centre D-ad, wall.end.end W-ad' &&
    adFirst.segments.map((s) => s.text).join(', ') === '3000 mm, 3000 mm',
  `the server makes one string along the wall: its start, the door's centre and its end, 3000 mm and 3000 mm (${adFirst.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 2, `#pv-canvas g.dim[data-dim="${adFirst.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adFirst.id)).join() === adFirst.segments.map((s) => s.text).join(), `${name}'s plan draws the string with the server's values`);
}
check((await anna.locator('#pv-canvas g.auto-dim-pick').count()) === 0, 'the picks go once the string is asked for');
await shot(anna, 'anna-auto-dimension');

// The door's edges, asked for in the tool's options.
await anna.locator('#pv-side select[data-key="auto-dim-openings"]').selectOption('edges');
await anna.waitForFunction(() => window.spare.autoDimensions.openings === 'edges');
await clickModel(anna, ...adOnWall);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"]');
await clickModel(anna, ...adEmpty[1]);
await adHeld(ben, '(l) => l.length === 2');
const adEdges = (await adListed()).find((d) => d.id !== adFirst.id);
check(
  adEdges.references.map((r) => `${r.feature} ${r.element}`).join(', ') === 'wall.end.start W-ad, edge.start D-ad, edge.end D-ad, wall.end.end W-ad' &&
    adEdges.segments.map((s) => s.text).join(', ') === '2550 mm, 900 mm, 2550 mm',
  `with the edges asked for, the string runs from the wall's start to each edge of the door and on to its end (${adEdges.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${adEdges.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adEdges.id)).join() === adEdges.segments.map((s) => s.text).join(), `${name}'s plan draws the second string with the server's values`);
}

// Each string is one step: two undos take them away, in both pages and the server.
await anna.keyboard.press('Escape');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await adHeld(ben, `(l) => l.length === 1 && l[0].id === "${adFirst.id}"`);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await adHeld(ben, '(l) => l.length === 0');
await adHeld(anna, '(l) => l.length === 0');
check((await adListed()).length === 0, "Anna's two undos take both strings away, in the server and both pages");
for (const page of [anna, ben]) await page.waitForFunction(() => !document.querySelector('#pv-canvas g.dim[data-kind="dimension"]'));
pass('neither page draws a string any more');

// A second wall 3 m beside the first, and two grid lines across both, at x 3170 and 6230, where no
// grid of the sections before lies.
await anna.evaluate((level) => {
  window.spare.edit('wall.draw', { element: 'W-ad2', type: 'wall-concrete-200', level, start: ['2000', '7000'], end: ['8000', '7000'], height: '2700 mm' });
  window.spare.edit('grid.create', { grid: 'G-ad1', name: 'AD1', x0: '3170', y0: '1000', x1: '3170', y1: '9000' });
  window.spare.edit('grid.create', { grid: 'G-ad2', name: 'AD2', x0: '6230', y0: '1000', x1: '6230', y1: '9000' });
}, adLevel.level);
for (const page of [anna, ben]) {
  await page.waitForSelector('#pv-canvas g.element[data-id="W-ad2"]', { state: 'attached' });
  await page.waitForSelector('#pv-canvas g.datum.own[data-datum="G-ad2"]', { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
// The first of `points` where a press in Anna's plan reaches the grid line `id`.
const adOnGrid = (id, points) =>
  anna.evaluate(
    ([grid, tries]) => {
      const svg = document.querySelector('#pv-canvas svg');
      for (const [x, y] of tries) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        const hit = document.elementFromPoint(at.x, at.y);
        if (hit && svg.contains(hit) && hit.closest('g.datum.own')?.dataset.datum === grid) return [x, y];
      }
      return null;
    },
    [id, points],
  );
// An empty place in Anna's plan as it is now: the strings made below are drawn where they go.
const adFree = () => adWhere(anna, null, [[4000, 5500], [5800, 5500], [4000, 2500], [5800, 2500], [4000, 8500], [5800, 8500], [7000, 5500], [2600, 5500]]);
const adOnWallNow = await adWhere(anna, 'W-ad', [[3600, 4000], [4000, 4000], [7000, 4000], [2500, 4000], [6800, 4000], [7500, 4000]]);
const adOnDoor = await adWhere(anna, 'D-ad', [[5000, 4000], [4800, 4000], [5200, 4000], [5000, 3950], [5000, 4050], [4700, 4000], [5300, 4000]]);
const adOnSecond = await adWhere(anna, 'W-ad2', [[4000, 7000], [5000, 7000], [7000, 7000], [2500, 7000], [7500, 7000], [3600, 7000]]);
check(
  adOnWallNow !== null && adOnDoor !== null && adOnSecond !== null && (await adFree()) !== null,
  `presses at ${JSON.stringify([adOnWallNow, adOnDoor, adOnSecond])} reach the first wall, the door and the second wall, and ${JSON.stringify(await adFree())} nothing drawn`,
);

// The tool again. A press on the door picks the wall it is in, as the tool picks walls.
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:auto-dim"]').click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
await clickModel(anna, ...adOnDoor);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check(
  (await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad' &&
    (await anna.locator('#pv-side [data-problem="auto-dim"]').count()) === 0,
  'a press on the door picks the wall it is in, and nothing is refused',
);

// Walls side by side, by their reference lines, with the one wall picked: there is one place to
// measure to. The server refuses the string, the tool's palette says why in the server's words,
// and the pick stays, to add to and try again.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('walls');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-measure"]');
await anna.locator('#pv-side select[data-key="auto-dim-measure"]').selectOption('lines');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'walls' && window.spare.autoDimensions.measure === 'lines');
await clickModel(anna, ...(await adFree()));
await anna.waitForSelector('#pv-side [data-problem="auto-dim"]');
const adRefusal = await anna.locator('#pv-side [data-problem="auto-dim"]').textContent();
check(
  adRefusal === 'There is only one place there to measure to, and a dimension measures between two at least.',
  `the refusal shows beside the tool in the server's words (${adRefusal})`,
);
check(
  (await anna.locator('#pv-canvas g.auto-dim-pick[data-element="W-ad"]').count()) === 1 &&
    (await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'W-ad' &&
    (await adListed()).length === 0,
  'the pick stays after the refusal, and the server holds no string',
);

// By their faces, with the second wall picked too: the string runs across both, each wall's
// thickness (its type's, as the server lists it: a section before lines the concrete) and the 3 m
// between their lines less one thickness; the picks go once the server takes it.
const adThickness = (await asAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200').thickness;
const adFaces = [adThickness, `${3000 - parseFloat(adThickness)} mm`, adThickness].join(', ');
await anna.locator('#pv-side select[data-key="auto-dim-measure"]').selectOption('faces');
await anna.waitForFunction(() => window.spare.autoDimensions.measure === 'faces');
await clickModel(anna, ...adOnSecond);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="1"][data-element="W-ad2"]');
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 1');
const [adAcross] = await adListed();
check(
  adAcross.layout.kind === 'vertical' &&
    adAcross.references.map((r) => r.element).join() === 'W-ad,W-ad,W-ad2,W-ad2' &&
    adAcross.references.every((r) => r.feature.startsWith('wall.face.')) &&
    adAcross.segments.map((s) => s.text).join(', ') === adFaces,
  `walls side by side: the string runs across both walls' faces, ${adFaces} (${adAcross.segments.map((s) => s.text).join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((at) => document.querySelectorAll(at).length === 3, `#pv-canvas g.dim[data-dim="${adAcross.id}"] text.dimt[data-segment]`);
  check((await adTexts(page, adAcross.id)).join() === adAcross.segments.map((s) => s.text).join(), `${name}'s plan draws the string across the walls with the server's values`);
}
await anna.waitForFunction(() => !document.querySelector('#pv-canvas g.auto-dim-pick'));
pass('the picks go once the server takes the string');

// A wall's openings with the grid lines across it, ticked in the tool's options: the string takes
// both grid lines as well as the wall's ends and the door's centre.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('openings');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-openings"]');
await anna.locator('#pv-side select[data-key="auto-dim-openings"]').selectOption('centres');
await anna.locator('#pv-side input[data-key="auto-dim-grids"]').check();
await anna.waitForFunction(() => {
  const ad = window.spare.autoDimensions;
  return ad.what === 'openings' && ad.openings === 'centres' && ad.grids === true;
});
await clickModel(anna, ...adOnWallNow);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 2');
const adWithGrids = (await adListed()).find((d) => d.id !== adAcross.id);
const adWithGridsRefs = adWithGrids.references.map((r) => `${r.feature} ${r.element}`);
check(
  ['wall.end.start W-ad', 'grid.line G-ad1', 'centre D-ad', 'grid.line G-ad2', 'wall.end.end W-ad'].every((r) => adWithGridsRefs.includes(r)),
  `with the grids box ticked, the string takes the grid lines across the wall (${adWithGridsRefs.join(', ')})`,
);

// Grid lines: Anna picks AD1, and the string runs across it and every straight grid line that runs
// with it, AD2 among them; both pages draw it with the server's values.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('grid');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'grid' && window.spare.autoDimensions.picks.length === 0);
const adOnFirstGrid = await adOnGrid('G-ad1', [[3170, 5000], [3170, 6000], [3170, 3000], [3170, 8000], [3170, 2000], [3170, 8800], [3170, 1200], [3170, 4500]]);
check(adOnFirstGrid !== null, `a press at ${JSON.stringify(adOnFirstGrid)} reaches grid AD1`);
await clickModel(anna, ...adOnFirstGrid);
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="G-ad1"]');
check((await anna.locator('#pv-side [data-auto-dim-picks] li').allTextContents()).join() === 'AD1', "Anna picks grid AD1, and the tool's palette lists it by its name");
await clickModel(anna, ...(await adFree()));
await adHeld(ben, '(l) => l.length === 3');
const adAlongGrids = (await adListed()).find((d) => d.id !== adAcross.id && d.id !== adWithGrids.id);
const adAlongGridsRefs = adAlongGrids.references.map((r) => `${r.feature} ${r.element}`);
check(
  adAlongGrids.references.every((r) => r.feature === 'grid.line') && adAlongGridsRefs.includes('grid.line G-ad1') && adAlongGridsRefs.includes('grid.line G-ad2'),
  `the string of grid lines runs across AD1 and AD2 (${adAlongGridsRefs.join(', ')})`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(
    ([at, count]) => document.querySelectorAll(at).length === count,
    [`#pv-canvas g.dim[data-dim="${adAlongGrids.id}"] text.dimt[data-segment]`, adAlongGrids.segments.length],
  );
  check((await adTexts(page, adAlongGrids.id)).join() === adAlongGrids.segments.map((s) => s.text).join(), `${name}'s plan draws the string of grid lines with the server's values`);
}

// The tool's own presses. A column, and a grid line AD3 at an angle across the first wall at x 7000,
// where no string drawn above lies.
if (!(await asAnna('columns')).types.some((t) => t.id === 'column-concrete-400x400')) {
  await anna.evaluate(() => window.spare.edit('column.defaults', {}));
  await until(() => asAnna('columns'), (view) => view.types.some((t) => t.id === 'column-concrete-400x400'), 'the default column types are made');
}
await anna.evaluate((level) => {
  window.spare.edit('column.place', { element: 'AD-col', type: 'column-concrete-400x400', level, at: ['7600', '1500'], height: '2700 mm' });
  window.spare.edit('grid.create', { grid: 'G-ad3', name: 'AD3', x0: '6600', y0: '3000', x1: '7400', y1: '5000' });
}, adLevel.level);
for (const page of [anna, ben]) {
  await page.waitForFunction(() => window.spare.elements.get('AD-col')?.shape);
  await page.waitForSelector('#pv-canvas g.datum.own[data-datum="G-ad3"]', { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
const adOnColumn = await adWhere(anna, 'AD-col', [[7600, 1500], [7500, 1400], [7700, 1600], [7500, 1600], [7700, 1400]]);
const adOnWallLast = () => adWhere(anna, 'W-ad', [[3600, 4000], [4000, 4000], [2500, 4000], [4400, 4000], [5800, 4000], [6600, 4000]]);
// An empty place in Anna's plan as it is now, among more than adFree tries: the strings above take
// some of those.
const adRoom = () =>
  adWhere(anna, null, [[5000, 6300], [3600, 6300], [7000, 6300], [5000, 3200], [4000, 1200], [5000, 1200], [2600, 3200], [5000, 9500], [4000, 8500], [5800, 8500], [4000, 5500], [5800, 5500]]);
check(
  adOnColumn !== null && (await adOnWallLast()) !== null && (await adRoom()) !== null,
  `presses at ${JSON.stringify([adOnColumn, await adOnWallLast()])} reach Anna's column and her first wall, and ${JSON.stringify(await adRoom())} nothing drawn`,
);
// Anna's page's socket is listened to from here: each dimension.auto it sends, and each entry of one
// of hers that comes back.
await anna.evaluate(() => {
  const heard = { sent: 0, entries: 0 };
  const listened = new WeakSet();
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'dimension.auto') heard.sent += 1;
    if (!listened.has(this)) {
      listened.add(this);
      this.addEventListener('message', (event) => {
        const got = JSON.parse(event.data);
        if (got.t === 'entry' && got.entry.cmd === 'dimension.auto' && got.entry.client === window.spare.client) heard.entries += 1;
      });
    }
    return send.call(this, data);
  };
  window.adHeard = heard;
});
const adHeardNow = () => anna.evaluate(() => ({ ...window.adHeard, pending: window.spare.pending.length, picks: window.spare.autoDimensions.picks.map((pick) => pick.id), says: document.querySelector('#toast-m')?.textContent ?? '' }));

// A press on something that is not a wall picks nothing, says why in words, and sends nothing.
await anna.locator('#pv-side select[data-key="auto-dim-what"]').selectOption('openings');
await anna.waitForFunction(() => window.spare.autoDimensions.what === 'openings' && window.spare.autoDimensions.picks.length === 0);
const adNotAWall = `${await anna.evaluate(() => window.spare.elements.get('AD-col').el.name || 'AD-col')} is not a wall, nor a door, window or opening in one: pick walls.`;
await clickModel(anna, ...adOnColumn);
const adColumnPressed = await adHeardNow();
check(adColumnPressed.picks.length === 0 && adColumnPressed.says === adNotAWall, `a press on the column picks nothing, and says why (${JSON.stringify(adColumnPressed)})`);
await clickModel(anna, ...(await adRoom()));
const adNothingPicked = await adHeardNow();
check(
  adNothingPicked.sent === 0 && adNothingPicked.pending === 0 && adNothingPicked.says === 'Pick a wall first.' && (await adListed()).length === 3,
  `so a press on an empty place then sends nothing and asks for a wall first (${JSON.stringify(adNothingPicked)})`,
);
await clickModel(anna, ...(await adOnWallLast()));
await clickModel(anna, ...adOnColumn);
const adWallKept = await adHeardNow();
check(adWallKept.picks.join() === 'W-ad' && adWallKept.says === adNotAWall && adWallKept.sent === 0, `with her wall picked, a press on the column leaves the pick as it was (${JSON.stringify(adWallKept)})`);

// A double click on an empty place is one action: one string, one entry of the log, never two.
// The grid line at an angle is left out of it, and the tool's palette shows the server's note.
const [adDoubleX, adDoubleY] = await onScreen(anna, ...(await adRoom()));
await anna.mouse.dblclick(adDoubleX, adDoubleY);
await anna.waitForFunction(() => window.adHeard.entries >= 1 && window.spare.pending.length === 0);
await adHeld(ben, '(l) => l.length >= 4');
const adDoubled = await adHeardNow();
const adWithNote = (await adListed()).filter((d) => ![adAcross.id, adWithGrids.id, adAlongGrids.id].includes(d.id));
check(
  adDoubled.sent === 1 && adDoubled.entries === 1 && adWithNote.length === 1,
  `a double click on an empty place sends one string and the log takes one entry (${JSON.stringify(adDoubled)}; ${adWithNote.length} new strings)`,
);
const adNote = adWithNote[0].note;
await anna.waitForSelector('#pv-side [data-auto-dim-note]');
check(
  typeof adNote === 'string' && adNote.includes('grid G-ad3 crosses W-ad at an angle') && (await anna.locator('#pv-side [data-auto-dim-note]').textContent()) === adNote,
  `the grid line at an angle is left out, and the tool's palette shows the server's note on it (${adNote})`,
);

// The note is on the string just made: it goes when the picks change, and when the tool is put down.
await clickModel(anna, ...(await adOnWallLast()));
await anna.waitForSelector('#pv-canvas g.auto-dim-pick[data-pick="0"][data-element="W-ad"]');
check((await anna.locator('#pv-side [data-auto-dim-note]').count()) === 0, 'once she picks a wall again, the note on the last string goes from the palette');
await clickModel(anna, ...(await adRoom()));
await adHeld(ben, '(l) => l.length === 5');
await anna.waitForSelector('#pv-side [data-auto-dim-note]');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:auto-dim"]').click();
await anna.waitForFunction(() => S.tool === 'auto-dim');
await anna.waitForSelector('#pv-side select[data-key="auto-dim-what"]');
check((await anna.locator('#pv-side [data-auto-dim-note]').count()) === 0, 'put down and taken up again, the tool shows no note of a string made before');
await anna.evaluate(() => ACT.seltool());
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the auto dimensions, matches the server's`);
}
