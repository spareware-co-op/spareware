console.log('\n   The Report button, at the top right of every screen');
// Covers: app/core/top-bar.js app/core/registry.js app/core/hub.js app/tools/help/report.js
//   server/src/report.rs server/src/report/ crates/construct-report/
// The Report button is at the top right of the plan and of the 3D view, on Anna's page and on
// Ben's, with its name and what it does on hover. Anna clicks it with nothing selected: the report
// opens at once, every part it holds ticked; she writes one line and what she was doing and sends
// it. It is numbered after the last, received, and in her own list; the co-op's issue for it is
// never in what her page is answered.
const rbButton = '.rb-title .h-act [data-topbar="report"]';
async function rbAtTopRight(page, where) {
  await page.waitForSelector(rbButton, { state: 'visible' });
  const at = await page.locator(rbButton).boundingBox();
  const size = page.viewportSize();
  check(
    at.x > size.width * 0.6 && at.y + at.height < 60,
    `the Report button is at the top right of ${where} (${Math.round(at.x)}, ${Math.round(at.y)})`,
  );
}
await anna.click('#browser [data-act="view"][data-a="l1"]');
await rbAtTopRight(anna, "Anna's plan");
check(
  (await anna.locator(rbButton).getAttribute('title')).startsWith('Report a problem') &&
    (await anna.locator(rbButton).textContent()) === 'Report',
  'it is named Report, and says what it does on hover',
);
await shot(anna, 'report-button-plan');
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForSelector('#iso-canvas canvas');
await rbAtTopRight(anna, "Anna's 3D view");
await shot(anna, 'report-button-3d');
await rbAtTopRight(ben, "Ben's page");
await anna.click('#browser [data-act="view"][data-a="l1"]');
await anna.click(rbButton);
await anna.waitForSelector('#dlg [data-report-summary]');
const rbParts = await anna
  .locator('#dlg input[data-report-part]')
  .evaluateAll((boxes) => boxes.map((b) => [b.dataset.reportPart, b.checked]));
check(
  (await anna.locator('#dlg-h').textContent()) === 'Report a problem' &&
    rbParts.length > 0 &&
    rbParts.every(([, ticked]) => ticked),
  `one click opens the report, every part it holds ticked (${rbParts.map(([part]) => part).join(', ')})`,
);
await anna.locator('#dlg [data-report-summary]').fill('The door tag sits on the wall line');
await anna.locator('#dlg [data-report-words]').fill('I zoomed in on the ground floor and the tag was on the wall.');
await shot(anna, 'report-button-report');
await anna.click('#dlg [data-act="stackreportsend"]');
await anna.waitForSelector('#dlg [data-report-number]');
const rbNumber = Number(await anna.locator('#dlg [data-report-number]').getAttribute('data-report-number'));
check(
  rbNumber > reportNumber && (await anna.locator('#dlg [data-report-state]').textContent()) === 'Received',
  `it is sent as report ${rbNumber}, after the last, and received`,
);
await shot(anna, 'report-button-sent');
const rbKept = await anna.evaluate((n) => fetch(`/api/reports/${n}`).then((r) => r.json()), rbNumber);
const rbMine = await anna.evaluate(() => fetch('/api/reports').then((r) => r.json()));
check(
  rbKept.report.summary === 'The door tag sits on the wall line' &&
    rbKept.tracked === undefined &&
    rbMine.some((listed) => listed.number === rbNumber && listed.shown === 'Received'),
  "the server kept what she wrote, her own list has it, and the co-op's issue for it is not in her answer",
);
await anna.click('#dlg [data-act="dgclose"]');
await anna.keyboard.press('Escape');
