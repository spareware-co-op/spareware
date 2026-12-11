console.log('\n   Select many: the right-click menu, the count on the status bar and the Filter dialog');
// Covers: app/core/context-menu.js app/core/selection.js app/core/nav2d.js app/core/registry.js
//   app/core/frame.js app/core/dialogs.js app/connect.js app/connect.css
// On the select deck (two sections before), with nothing chosen, the count at the right of Anna's
// status bar reads ":0" and opens nothing. A right-click on empty paper in her plan opens the view's
// menu: Select Previous, Select All Instances (greyed, nothing being chosen), a line, then Zoom In
// Region, Zoom Out (2x), Zoom To Fit, Previous Pan/Zoom and Next Pan/Zoom; Esc closes it. With one
// wall chosen the count reads ":1", a right-click lets go of nothing, and Select All Instances >
// In Entire Project chooses every wall of its type, on every level, as the ribbon's button does; SA
// typed at the page does the same. With that wall and a grid line chosen, the count opens the Filter
// dialog: each category with its count, both ticked, Check All greyed, "Total Selected Items: 2";
// Check None and Check All untick and tick both; with the grid lines' category unticked, OK keeps only
// the wall. From the menu, Zoom Out (2x) moves the view, Previous Pan/Zoom takes it back, Next Pan/Zoom
// on again, and Previous Pan/Zoom back to where it was. Ben's page chooses nothing of all this.
const scAt = (at) => (Array.isArray(at) ? at : [at.x, at.y]);
const scCount = (page) =>
  page.evaluate(() => {
    const button = document.querySelector('#status-r [data-selection-total]');
    return button ? { n: button.dataset.selectionTotal, text: button.textContent, off: button.disabled } : null;
  });
const scWaitCount = async (page, n, what) => {
  await page
    .waitForFunction((want) => document.querySelector('#status-r [data-selection-total]')?.dataset.selectionTotal === String(want), n)
    .catch(() => {});
  const got = await scCount(page);
  check(got?.n === String(n) && got.text.endsWith(`:${n}`), `${what} (${JSON.stringify(got)})`);
  return got;
};
// What the menu shows: its entries in order, "|" for a line, "(greyed)" after a greyed one; and the submenu's.
const scMenu = (page) =>
  page.evaluate(() => {
    const menu = document.getElementById('ctx-menu');
    if (!menu) return null;
    const words = (list) =>
      [...list.querySelectorAll(':scope > li')].map((li) =>
        li.getAttribute('role') === 'separator' ? '|' : `${li.firstChild.textContent}${li.getAttribute('aria-disabled') === 'true' ? ' (greyed)' : ''}`,
      );
    const sub = menu.querySelector(':scope > li[aria-haspopup] > ul');
    return { top: words(menu), sub: sub ? words(sub) : [] };
  });
const scOpenMenu = async (page) => {
  const [x, y] = scAt(smNothing);
  await page.mouse.move(x, y, { steps: 2 });
  await page.mouse.click(x, y, { button: 'right' });
  await page.waitForSelector('#ctx-menu', { timeout: 5000 }).catch(() => {});
  return scMenu(page);
};
const scRun = async (page, label) => {
  await page.locator('#ctx-menu > li[role="menuitem"]', { hasText: label }).first().click();
  await page.waitForSelector('#ctx-menu', { state: 'detached', timeout: 5000 }).catch(() => {});
};
const scZoom = (page) => page.evaluate(() => S.zoom);

// Nothing chosen: ":0", and the count opens nothing.
await smWaitChosen(anna, [], 'nothing is chosen at the start');
const scNone = await scWaitCount(anna, 0, 'the status bar counts nothing chosen as ":0"');
check(scNone?.off === true, 'and its Filter button does nothing while nothing is chosen');

// The menu, with nothing chosen.
const scFirst = await scOpenMenu(anna);
const scLabels = scFirst?.top.map((one) => one.replace(' (greyed)', '')) ?? [];
check(
  scLabels.join(', ') === 'Select Previous, Select All Instances, |, Zoom In Region, Zoom Out (2x), Zoom To Fit, Previous Pan/Zoom, Next Pan/Zoom',
  `a right-click in the plan opens the view's menu (${JSON.stringify(scFirst)})`,
);
check(scFirst?.top.includes('Select All Instances (greyed)'), 'Select All Instances is greyed with nothing chosen');
check(scFirst?.sub.join(', ') === 'Visible in View (greyed), In Entire Project (greyed)', `its submenu holds Visible in View and In Entire Project (${scFirst?.sub.join(', ')})`);
check((await ben.locator('#ctx-menu').count()) === 0, "Ben's page shows no menu");
await anna.keyboard.press('Escape');
await anna.waitForSelector('#ctx-menu', { state: 'detached', timeout: 5000 }).catch(() => {});
check((await anna.locator('#ctx-menu').count()) === 0, 'Esc closes the menu');

// One wall chosen: the menu's Select All Instances > In Entire Project, and SA.
check(smDeckWalls.includes('W-sb'), `W-sb is one of the deck's walls of the type (${smDeckWalls.join(', ')})`);
await smClick(anna, smOnB);
await smWaitChosen(anna, ['W-sb'], 'a click chooses one wall');
await scWaitCount(anna, 1, 'the status bar counts it: ":1"');
const scWithOne = await scOpenMenu(anna);
await smWaitChosen(anna, ['W-sb'], 'a right-click lets go of nothing chosen');
check(scWithOne?.top.includes('Select All Instances') && scWithOne?.sub.join(', ') === 'Visible in View, In Entire Project', `with a wall chosen, Select All Instances and both its entries can be used (${JSON.stringify(scWithOne)})`);
await anna.locator('#ctx-menu > li[aria-haspopup]', { hasText: 'Select All Instances' }).first().hover();
await anna.locator('#ctx-menu ul.ctx-sub > li', { hasText: 'In Entire Project' }).first().click();
await smWaitChosen(anna, smOfType, "the menu's In Entire Project chooses every wall of the type, on every level");
await scWaitCount(anna, smOfType.length, 'and the status bar counts them');
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'Deselect all lets go of them');
await smClick(anna, smOnB);
await smWaitChosen(anna, ['W-sb'], 'the wall chosen again');
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('s');
await anna.keyboard.press('a');
await smWaitChosen(anna, smOfType, 'SA chooses every wall of the type in the entire project');
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'and Deselect all lets go of them again');

// The Filter dialog, from the count.
await smClick(anna, smOnB);
await smClick(anna, smOn[smGrid], 'Control');
await smWaitChosen(anna, ['W-sb', smGrid], 'a wall and a grid line chosen');
await scWaitCount(anna, 2, 'the status bar counts both');
await anna.click('#status-r [data-act="stackselectionfilterdialog"]');
await anna.waitForSelector('#stack-manage table[data-filter-dialog]', { timeout: 10000 }).catch(() => {});
const scRows = () =>
  anna.locator('#stack-manage tr[data-filter-category]').evaluateAll((rows) =>
    rows.map((row) => ({ category: row.dataset.filterCategory, n: row.querySelector('td.num').textContent, on: row.querySelector('input').checked })),
  );
const scButtons = () =>
  anna.evaluate(() => ({
    all: document.querySelector('#stack-manage [data-act="stackfiltercheckall"]')?.disabled,
    none: document.querySelector('#stack-manage [data-act="stackfilterchecknone"]')?.disabled,
    total: document.querySelector('#stack-manage [data-filter-total]')?.textContent,
    title: document.querySelector('#dlg')?.textContent.includes('Filter'),
  }));
const scWall = smParams.category?.name;
const scOpened = await scRows();
check(
  scOpened.length === 2 && scOpened.every((row) => row.n === '1' && row.on) && scOpened.some((row) => row.category === scWall),
  `the Filter dialog lists each category with its count, both ticked (${JSON.stringify(scOpened)})`,
);
const scGridCategory = scOpened.find((row) => row.category !== scWall)?.category;
const scAtFirst = await scButtons();
check(scAtFirst.title && scAtFirst.all === true && scAtFirst.none === false && scAtFirst.total === 'Total Selected Items: 2', `Check All is greyed while all are ticked, and the total is 2 (${JSON.stringify(scAtFirst)})`);
await anna.click('#stack-manage [data-act="stackfilterchecknone"]');
await anna.waitForSelector('#stack-manage [data-filter-total="0"]', { timeout: 5000 }).catch(() => {});
const scNoneTicked = await scRows();
check(scNoneTicked.every((row) => !row.on) && (await scButtons()).none === true, `Check None unticks both and is greyed then (${JSON.stringify(scNoneTicked)})`);
await anna.click('#stack-manage [data-act="stackfiltercheckall"]');
await anna.waitForSelector('#stack-manage [data-filter-total="2"]', { timeout: 5000 }).catch(() => {});
check((await scRows()).every((row) => row.on), 'Check All ticks both again');
await anna.locator(`#stack-manage input[data-chg="stackfiltertick"][data-category="${scGridCategory}"]`).click();
await anna.waitForSelector('#stack-manage [data-filter-total="1"]', { timeout: 5000 }).catch(() => {});
const scOneTicked = await scButtons();
check(scOneTicked.total === 'Total Selected Items: 1' && scOneTicked.all === false, `with the grid lines' category unticked the total is 1 and Check All can be used (${JSON.stringify(scOneTicked)})`);
await anna.click('#stack-manage [data-act="stackfilterok"]');
await smWaitChosen(anna, ['W-sb'], 'OK keeps only the wall chosen');
await scWaitCount(anna, 1, 'and the status bar counts one');
check(!(await anna.evaluate(() => !document.getElementById('dlg')?.hidden)), 'OK closes the dialog');
await anna.click('#pv-side [data-act="deselect"]').catch(() => anna.keyboard.press('Escape'));
await smWaitChosen(anna, [], 'nothing chosen again');

// The zoom entries: out, back, on again, and back to where the view was.
const scZ0 = await scZoom(anna);
await scOpenMenu(anna);
await scRun(anna, 'Zoom Out (2x)');
await anna.waitForFunction((z) => S.zoom !== z, scZ0, { timeout: 5000 }).catch(() => {});
const scZ1 = await scZoom(anna);
check(scZ1 !== scZ0, `Zoom Out (2x) from the menu zooms the view out (${scZ0} to ${scZ1})`);
const scAfterOut = await scOpenMenu(anna);
check(scAfterOut?.top.includes('Next Pan/Zoom (greyed)') && scAfterOut?.top.includes('Previous Pan/Zoom'), `after a move, Next Pan/Zoom is greyed and Previous Pan/Zoom is not (${scAfterOut?.top.join(', ')})`);
await scRun(anna, 'Previous Pan/Zoom');
await anna.waitForFunction((z) => S.zoom === z, scZ0, { timeout: 5000 }).catch(() => {});
check((await scZoom(anna)) === scZ0, 'Previous Pan/Zoom takes the view back');
await scOpenMenu(anna);
await scRun(anna, 'Next Pan/Zoom');
await anna.waitForFunction((z) => S.zoom === z, scZ1, { timeout: 5000 }).catch(() => {});
check((await scZoom(anna)) === scZ1, 'Next Pan/Zoom takes it on again');
await scOpenMenu(anna);
await scRun(anna, 'Previous Pan/Zoom');
await anna.waitForFunction((z) => S.zoom === z, scZ0, { timeout: 5000 }).catch(() => {});
check((await scZoom(anna)) === scZ0, 'and Previous Pan/Zoom back to where it was');
check((await smChosen(ben)).length === 0, "Ben's page chooses nothing of Anna's");
