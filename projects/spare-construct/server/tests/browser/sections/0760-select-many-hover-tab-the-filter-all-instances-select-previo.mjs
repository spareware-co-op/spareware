console.log('\n   Select many: hover, Tab, the filter, all instances, select previous');
// Covers: app/core/selection.js app/core/registry.js app/tools/architecture/wall.js
//   app/tools/architecture/grid.js app/connect.css server/src/service.rs server/src/http.rs
// On the select deck (the section before), Anna draws two walls more, joined end to end with the
// upright wall W-sc into a chain of three, a grid line across one of them, and, on a level of its
// own, one more wall of the same type. What is under her pointer is lit in her plan, and nothing in
// Ben's; over the server's drawing of the plan a lit wall shows its outline, and once her pointer
// rests on it the status bar and a tooltip name it by its category and type, as the server reads
// them. Over the chain's middle wall, Tab offers the chain: all three are lit, the status bar names
// the chain, and a click chooses all three; Esc lets go of them. Where the grid line crosses that
// wall, Tab offers the wall, then its chain, then the grid
// line drawn under it, and a click chooses the grid line. With two walls and both grid lines chosen,
// the tab reads "Modify | Multi-Select", and
// unticking "grid" in the palette holds the grid lines aside, and ticking it brings them back. With
// one wall chosen, Select all instances in view chooses every wall of its type drawn on the deck, and
// in the model those and the wall on the other level too. Ctrl and the left arrow chooses again what
// was chosen before.
const smMore = {
  'W-se': [['9000', '5000'], ['11000', '5000']],
  'W-sf': [['11000', '5000'], ['11000', '7000']],
};
const smChain = ['W-sc', 'W-se', 'W-sf'];
const smGrid2 = 'G-sm2';
const smLevel2 = { level: 'SM-L2', name: 'Select deck 2', elevation: '53000 mm' };
const smAway = 'W-sg';
const smType = 'wall-concrete-200';
// The IDs lit under the pointer in a page's plan, sorted.
const smLit = (page) =>
  page.evaluate(() =>
    [...new Set([...document.querySelectorAll('#pv-canvas .sel-hover')].map((n) => n.dataset.id ?? n.dataset.datum ?? '?'))].sort(),
  );
const smWaitLit = async (page, want, what) => {
  const wanted = [...want].sort().join();
  await page
    .waitForFunction(
      (w) => [...new Set([...document.querySelectorAll('#pv-canvas .sel-hover')].map((n) => n.dataset.id ?? n.dataset.datum ?? '?'))].sort().join() === w,
      wanted,
    )
    .catch(() => {});
  const got = (await smLit(page)).join();
  check(got === wanted, `${what} (lit: ${got || 'nothing'})`);
};
const smPoint = async (page, at) => {
  const [x, y] = await onScreen(page, ...at);
  await page.mouse.move(x, y, { steps: 2 });
};

for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
}
await anna.evaluate(
  ([walls, level]) => {
    for (const [element, [start, end]] of Object.entries(walls)) {
      window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start, end, height: '2700 mm' });
    }
  },
  [smMore, smLevel.level],
);
await anna.evaluate((grid) => window.spare.edit('grid.create', { grid, name: 'SN', x0: '9800', y0: '4000', x1: '9800', y1: '6000' }), smGrid2);
await anna.evaluate((args) => window.spare.edit('level.create', args), smLevel2);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === smLevel2.level), 'the second select deck level is made');
await anna.evaluate(
  ([element, level]) => window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start: ['1000', '1000'], end: ['4000', '1000'], height: '2700 mm' }),
  [smAway, smLevel2.level],
);
for (const page of [anna, ben]) {
  for (const id of Object.keys(smMore)) await page.waitForSelector(`#pv-canvas g.element[data-id="${id}"]`, { state: 'attached' });
  await page.waitForSelector(`#pv-canvas g.datum.own[data-datum="${smGrid2}"]`, { state: 'attached' });
}
await anna.waitForFunction(() => window.spare.pending.length === 0);
await until(() => asAnna('kind/wall'), (seen) => smAway in (seen.pieces ?? {}), 'the wall on the second deck is made');
// The server's drawing of the plan, with the new walls in it, under Anna's live elements; a server built
// without the geometry kernel cannot draw a plan and answers so, and then the walls draw their own.
await anna.waitForFunction((ids) => {
  const drawn = window.spare.drawn;
  if (!drawn || drawn.view !== window.spare.openView) return false;
  return Boolean(drawn.error) || ids.every((id) => document.querySelector(`#pv-canvas svg.drawn g.drawn [data-element="${id}"]`));
}, Object.keys(smMore));
// The server joins the three walls end to end: the middle one with both others.
await anna
  .waitForFunction(() => {
    const joined = window.spare.elements.get('W-se')?.fill?.recipe?.args?.joins?.with ?? [];
    return joined.includes('W-sc') && joined.includes('W-sf');
  })
  .catch(() => {});
const smJoined = await anna.evaluate(() => window.spare.elements.get('W-se')?.fill?.recipe?.args?.joins?.with ?? []);
check(smJoined.includes('W-sc') && smJoined.includes('W-sf'), `the server joins the middle wall with both others (${smJoined.join(', ')})`);
const smOnMiddle = await smWhere(anna, 'W-se', [[10400, 5000], [10400, 5050], [10400, 4950], [10500, 5000]]);
const smCrossing = await smWhere(anna, 'W-se', [[9800, 5000], [9800, 5030], [9800, 4970]]);
const smOnGrid2 = await smWhere(anna, smGrid2, [[9800, 4400], [9800, 5600], [9800, 4300], [9800, 5700]]);
const smOnB = await smWhere(anna, 'W-sb', [[10200, 1000], [10200, 1050], [10200, 950]]);
const smNothing = await smWhere(anna, null, [[10200, -400], [9700, -400], [10700, -400]]);
check([smOnMiddle, smCrossing, smOnGrid2, smOnB, smNothing].every(Boolean), 'a press reaches the middle wall, the crossing, the new grid line, a wall, and nothing');
await anna.evaluate(() => document.activeElement?.blur());

// Hover: what is under the pointer is lit, in her plan alone.
await smPoint(anna, smOn['W-sa']);
await smWaitLit(anna, ['W-sa'], 'the wall under her pointer is lit');
check((await smLit(ben)).length === 0, "nothing is lit in Ben's plan");
const smLitStroke = await anna.evaluate(() => getComputedStyle(document.querySelector('#pv-canvas g.element[data-id="W-sa"] .body')).stroke);
check(!/^(none|transparent|rgba\([^)]*,\s*0\))$/.test(smLitStroke), `the wall lit shows its outline, over the server's drawing too (${smLitStroke})`);
// Once her pointer rests on it, the status bar and a tooltip over the plan name it: its category and
// type, as the server reads them.
const smParams = await asAnna('parameters/W-sa');
const smWords = `${smParams.category?.name} : ${smParams.type?.name}`;
check(Boolean(smParams.category?.name && smParams.type?.name), `the server reads the wall's category and type (${smWords})`);
const smNaming = () => anna.evaluate(() => [document.querySelector('#hint')?.textContent ?? '', document.querySelector('#pv-canvas')?.getAttribute('title') ?? '']);
await anna.waitForFunction((w) => document.querySelector('#hint')?.textContent === w, smWords).catch(() => {});
const smNamed = await smNaming();
check(smNamed[0] === smWords && smNamed[1] === smWords, `the status bar and a tooltip name the wall under her pointer (${smNamed.join(' | ')})`);
await smPoint(anna, smNothing);
await smWaitLit(anna, [], 'over empty paper nothing is lit');
const smUnnamed = await smNaming();
check(smUnnamed[0] !== smWords && smUnnamed[1] === '', `and nothing is named: the status bar shows its prompt again (${smUnnamed.join(' | ')})`);

// Tab: the chain of joined walls, then a click chooses it.
await smPoint(anna, smOnMiddle);
await smWaitLit(anna, ['W-se'], 'the middle wall is lit');
await anna.keyboard.press('Tab');
await smWaitLit(anna, smChain, 'Tab lights the chain of walls joined to it end to end');
const smChainWords = `${smWords}, and the chain it is joined in: ${smChain.length} in all`;
await anna.waitForFunction((w) => document.querySelector('#hint')?.textContent === w, smChainWords).catch(() => {});
const smChainNamed = await smNaming();
check(smChainNamed[0] === smChainWords, `the status bar names the chain Tab offers (${smChainNamed[0]})`);
await shot(anna, 'anna-select-chain');
await smClick(anna, smOnMiddle);
await smWaitChosen(anna, smChain, 'a click then chooses the whole chain');
check((await smChosen(ben)).length === 0, "Ben's page chooses nothing of Anna's");
await anna.keyboard.press('Escape');
await smWaitChosen(anna, [], 'Esc lets go of everything chosen');

// Tab where the grid line crosses the wall: the wall, its chain, then the grid line under it.
await smPoint(anna, smNothing);
await smPoint(anna, smCrossing);
await smWaitLit(anna, ['W-se'], 'where the grid line crosses the wall, the wall drawn over it is lit');
await anna.keyboard.press('Tab');
await smWaitLit(anna, smChain, 'Tab offers its chain');
await anna.keyboard.press('Tab');
await smWaitLit(anna, [smGrid2], 'Tab again offers the grid line under the wall');
await anna.keyboard.press('Shift+Tab');
await smWaitLit(anna, smChain, 'Shift and Tab goes back to the chain');
await anna.keyboard.press('Tab');
await smWaitLit(anna, [smGrid2], 'and Tab to the grid line again');
await smClick(anna, smCrossing);
await smWaitChosen(anna, [smGrid2], 'a click chooses the grid line that Tab offered');

// The filter: a kind unticked is held aside, and ticked again it comes back.
await smClick(anna, smOn['W-sa']);
await smClick(anna, smOnB, 'Control');
await smClick(anna, smOn[smGrid], 'Control');
await smClick(anna, smOnGrid2, 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb', smGrid, smGrid2], 'two walls and two grid lines chosen');
await anna.waitForSelector('#pv-side [data-selection-count="4"]');
const smTab = await anna.locator('#ribbon [role="tab"].ctx').evaluateAll((tabs) => tabs.map((t) => `${t.querySelector('.rb-ctxg')?.textContent} | ${t.querySelector('.rb-tl')?.textContent}`));
check(smTab.includes('Modify | Multi-Select'), `the tab reads "Modify | Multi-Select" (${smTab.join(', ')})`);
await anna.locator('#pv-side input[data-chg="stackselectionfilter"][data-kind="grid"]').click();
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'unticking grid in the palette holds the grid lines aside');
await anna.waitForSelector('#pv-side input[data-kind="grid"]:not(:checked)');
const smHeld = await anna.locator('#pv-side tr[data-selection-kind="grid"] td').textContent();
check(smHeld === '2', `the palette still shows the two grid lines held aside, unticked (${smHeld})`);
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas .sel-many').length === 2);
pass('only the two walls are marked in her plan');
await anna.locator('#pv-side input[data-chg="stackselectionfilter"][data-kind="grid"]').click();
await smWaitChosen(anna, ['W-sa', 'W-sb', smGrid, smGrid2], 'ticking grid again brings them back');

// Select all instances: in the view, then in the model.
await smClick(anna, smOn['W-sa']);
await smWaitChosen(anna, ['W-sa'], 'one wall chosen');
const smInView = anna.locator('#ribbon [data-act="stackselectinview"]').filter({ visible: true }).first();
if (!(await smInView.count())) await anna.locator('#ribbon [role="tab"]', { hasText: 'Walls' }).first().click();
await smInView.click();
const smDeckWalls = ['W-sa', 'W-sb', 'W-sc', 'W-sd', 'W-se', 'W-sf'];
await smWaitChosen(anna, smDeckWalls, 'Select all instances in view chooses every wall of its type drawn on the deck');
// Every wall of that type in the model, from each wall's own record as the server gives it.
const smOfType = [];
for (const [id, hash] of Object.entries((await asAnna('kind/wall')).pieces)) {
  if ((await asAnna(`record/${hash}`)).props?.['@type'] === smType) smOfType.push(id);
}
check(smOfType.includes(smAway) && smDeckWalls.every((id) => smOfType.includes(id)), `the model holds walls of that type on other levels too (${smOfType.length})`);
const smInModel = anna.locator('#ribbon [data-act="stackselectinmodel"]').filter({ visible: true }).first();
if (!(await smInModel.count())) await anna.locator('#ribbon [role="tab"]', { hasText: 'Multi-select' }).first().click();
await smInModel.click();
await smWaitChosen(anna, smOfType, 'Select all instances in the model chooses every wall of its type, on every level');
await anna.waitForSelector(`#pv-side [data-selection-count="${smOfType.length}"]`);
const smAllRows = await anna.locator('#pv-side table[data-selection] tr').evaluateAll((rows) => rows.map((r) => `${r.dataset.selectionKind} ${r.querySelector('td').textContent}`));
check(smAllRows.join(', ') === `wall ${smOfType.length}`, `the palette counts all of them as walls, those on other levels too (${smAllRows.join(', ')})`);

// Select previous.
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'Deselect all lets go of them');
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Control+ArrowLeft');
await smWaitChosen(anna, smOfType, 'Ctrl and the left arrow chooses them all again');
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'and Deselect all lets go of them again');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after hover, Tab and the filter, matches the server's`);
}
