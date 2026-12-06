console.log('\n   A new project and a model in it');
// Covers: app/core/files.js app/core/files-screens.js app/core/directory-live.js app/core/hub.js
//   app/core/browser.js app/core/channel.js server/src/projects.rs server/src/models.rs
//   server/src/templates.rs server/src/listing.rs server/src/directory_live.rs server/src/ws.rs
//   server/src/service.rs library/templates/ crates/construct-api/src/cloud/directory.rs
//   crates/construct-api/src/cloud/spaces.rs crates/construct-api/src/cloud/access.rs
//   crates/construct-api/policy/ crates/construct-api/src/cloud/tool.rs
// Ada, the administrator the section before this one made, with nothing seeded of hers, works in
// two browsers at once. In the first she asks for a new project with no name and is refused in the
// dialog, then makes Harbour, numbered 24-017, with its first team, Architecture, and her page
// opens it; her second page lists it at once and opens it. She makes a model, Tower, from the
// Architectural template: it opens, with Level 1 and Level 2 and its views, and the second page
// lists it at once. She draws a wall in it, loads the page again and finds the wall in Tower. She
// renames Tower Spire, and the second page shows Spire; there she puts Spire in the bin, and the
// first page, which has it open, closes it and says why; both show it in the team's bin, and she
// restores it from the first. In the second page she renames the project (a name another project
// has is refused in the dialog) to Pier, numbered 24-018, and the first shows it at once; from the
// first she puts it in the bin, and the second, which has it open, says it is closed to her now and
// opens her hub's other project; both list it in the hub's bin, and she restores it from there.
const npContext = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const npOther = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const np = await npContext.newPage();
const np2 = await npOther.newPage();
for (const [name, page] of [['Ada', np], ["Ada's second", np2]]) {
  page.on('pageerror', (e) => {
    console.error(`${name} page: ${e}`);
    process.exit(1);
  });
  await page.goto(`${base}/auth/login?hint=ada@example.test`);
  await page.waitForSelector('html[data-stack="ready"]');
  await page.waitForSelector('#saved[data-state="live"]');
}
const npToast = (page, words) =>
  page.waitForFunction((words) => document.getElementById('toast-m')?.textContent.includes(words), words);
const npProblem = '#dlg-b [data-problem="dialog"]:not([hidden])';

await np.click('#browser [data-act="stacknewproject"]');
await np.waitForSelector('#dlg:not([hidden]) [data-key="np-name"]');
check((await np.inputValue('#dlg-b [data-key="np-team"]')) === 'Architecture', 'New project offers a first team, Architecture');
await np.click('#dlg-f [data-act="stackmakeproject"]');
await np.waitForSelector(npProblem);
check((await np.textContent(npProblem)) === 'A project needs a name.', "a project with no name is refused in the dialog, in the server's words");
await np.fill('#dlg-b [data-key="np-name"]', 'Harbour');
await np.fill('#dlg-b [data-key="np-number"]', '24-017');
await np.click('#dlg-f [data-act="stackmakeproject"]');
await np.waitForFunction(() => document.querySelector('#stack-project')?.textContent === 'Harbour');
await np.waitForSelector('#saved[data-state="live"]');
const npProject = await np.evaluate(() => window.spare.project);
check(
  (await np.textContent('#browser [data-project-number]')) === '24-017' &&
    (await np.textContent(`#browser [data-act="stackproject"][data-a="${npProject}"]`)) === '24-017 Harbour' &&
    (await np.locator('#browser [data-act="stacknewmodel"]').count()) === 1,
  'Harbour, numbered 24-017, opens in her page, with its first team, which she is on',
);
await np2.waitForSelector(`#browser [data-act="stackproject"][data-a="${npProject}"]`);
pass('her second page lists it at once');
await np2.click(`#browser [data-act="stackproject"][data-a="${npProject}"]`);
await np2.waitForFunction(() => document.querySelector('#stack-project')?.textContent === 'Harbour');
await np2.waitForSelector('#saved[data-state="live"]');

await np.click('#browser [data-act="stacknewmodel"]');
await np.waitForSelector('#dlg:not([hidden]) [data-key="nm-name"]');
check((await np.inputValue('#dlg-b [data-key="nm-template"]')) === 'architectural', 'New model starts from the Architectural template');
await np.fill('#dlg-b [data-key="nm-name"]', 'Tower');
await np.click('#dlg-f [data-act="stackmakemodel"]');
await np.waitForFunction(() => window.spare.model?.name === 'Tower');
const npModel = await np.evaluate(() => window.spare.model.id);
const npAt = `/api/projects/${npProject}/models/${npModel}`;
const npRead = (page, path) => page.evaluate(async (path) => (await fetch(path)).json(), path);
const npLevels = (await npRead(np, `${npAt}/levels`)).map((level) => `${level.name} ${level.shown}`);
const npViews = (await npRead(np, `${npAt}/views`)).map((view) => view.name).sort();
check(
  npLevels.join() === 'Level 1 0 mm,Level 2 3000 mm' &&
    npViews.join() === '3D view,Level 1 ceiling plan,Level 1 plan,Level 2 ceiling plan,Level 2 plan' &&
    Object.keys(await npRead(np, `${npAt}/claims`)).length === 0,
  `Tower opens, made from the template: ${npLevels.join(', ')}; ${npViews.length} views; nothing of them held`,
);
const npLeaf = (id) => `#browser [data-act="stackmodel"][data-a="${id}"]`;
await np2.waitForSelector(npLeaf(npModel));
check((await np2.textContent(npLeaf(npModel))) === 'Tower', 'her second page lists Tower in the WIP folder at once');

await np.keyboard.press('Escape');
await np.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await np.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await np.waitForSelector('#pv-side select[data-key="wall-type"]');
await np.locator('#pv-side select[data-key="wall-type"]').selectOption({ label: 'Concrete 200' });
const npBox = await np.locator('#pv-canvas svg').boundingBox();
for (const share of [0.35, 0.65]) await np.mouse.click(npBox.x + npBox.width * share, npBox.y + npBox.height * 0.5);
await np.keyboard.press('Escape');
// The walls Ada's page holds, by ID.
const npWalls = (page) =>
  page.evaluate(() => [...window.spare.elements.values()].filter((piece) => piece.el.kind === 'wall').map((piece) => piece.el.id));
await np.waitForFunction(() => [...window.spare.elements.values()].some((piece) => piece.el.kind === 'wall'));
const [npWall] = await npWalls(np);
await np.waitForFunction(() => window.spare.pending.length === 0);
await np.reload();
await np.waitForSelector('html[data-stack="ready"]');
await np.waitForSelector('#saved[data-state="live"]');
if ((await np.evaluate(() => window.spare.project)) !== npProject) {
  await np.click(`#browser [data-act="stackproject"][data-a="${npProject}"]`);
}
await np.waitForFunction((id) => window.spare.model?.id === id, npModel);
await np.waitForFunction((id) => window.spare.elements.get(id)?.el.kind === 'wall', npWall);
check((await npWalls(np)).join() === npWall, 'she draws a wall in Tower, loads her page again, and finds it there');

await np.click(`#browser [data-act="stackrenamemodel"][data-a="${npModel}"]`);
await np.waitForSelector('#dlg:not([hidden]) [data-key="rm-name"]');
await np.fill('#dlg-b [data-key="rm-name"]', 'Spire');
await np.fill('#dlg-b [data-key="rm-package"]', 'Spire package');
await np.click('#dlg-f [data-act="stackrenamedmodel"]');
await np2.waitForFunction((leaf) => document.querySelector(leaf)?.textContent === 'Spire', npLeaf(npModel));
// Her own page reads the folders again on its own time too: wait on it as well.
await np.waitForFunction((leaf) => document.querySelector(leaf)?.textContent === 'Spire' && window.spare.model?.name === 'Spire', npLeaf(npModel));
check((await np.textContent(npLeaf(npModel))) === 'Spire' && (await np.evaluate(() => window.spare.model.name)) === 'Spire', 'she renames Tower Spire, and both pages show Spire at once');

await np2.click(`#browser [data-act="stackdeletemodel"][data-a="${npModel}"]`);
await np2.waitForSelector('#dlg:not([hidden]) [data-act="stackdeletemodelyes"]');
await np2.click('#dlg-f [data-act="stackdeletemodelyes"]');
await npToast(np, 'Spire is no longer in your team’s WIP folder.');
const npBinned = `#browser [data-binned-model="${npModel}"]`;
for (const page of [np, np2]) await page.waitForSelector(npBinned);
check(
  (await np.evaluate(() => window.spare.model)) === null &&
    (await np.locator(npLeaf(npModel)).count()) === 0 &&
    (await np.textContent(npBinned)).includes('Put in the bin by Ada'),
  'she puts Spire in the bin in her second page; the first, which had it open, closes it, says why, and shows it in the bin',
);
await np.click(`${npBinned} [data-act="stackrestoremodel"]`);
for (const page of [np, np2]) await page.waitForSelector(npLeaf(npModel));
check((await np2.locator(npBinned).count()) === 0, 'she restores it from the bin, and both pages list it in the WIP folder again');

await np2.click('#browser [data-act="stackrenameproject"]');
await np2.waitForSelector('#dlg:not([hidden]) [data-key="rp-name"]');
await np2.fill('#dlg-b [data-key="rp-name"]', 'First project');
await np2.click('#dlg-f [data-act="stackrenamedproject"]');
await np2.waitForSelector(npProblem);
check(
  (await np2.textContent(npProblem)) === 'This hub has a project named First project already.',
  "a name another project has is refused in the dialog, in the server's words",
);
await np2.fill('#dlg-b [data-key="rp-name"]', 'Pier');
await np2.fill('#dlg-b [data-key="rp-number"]', '24-018');
await np2.click('#dlg-f [data-act="stackrenamedproject"]');
await np.waitForFunction(() => document.querySelector('#stack-project')?.textContent === 'Pier');
check(
  (await np.textContent('#browser [data-project-number]')) === '24-018' &&
    (await np.textContent(`#browser [data-act="stackproject"][data-a="${npProject}"]`)) === '24-018 Pier',
  'she renames and renumbers the project in her second page, and the first shows Pier, 24-018, at once',
);

await np.click('#browser [data-act="stackbinproject"]');
await np.waitForSelector('#dlg:not([hidden]) [data-act="stackbinprojectyes"]');
await np.click('#dlg-f [data-act="stackbinprojectyes"]');
await npToast(np2, 'Pier is closed to you now.');
const npBinnedProject = `#browser [data-binned-project="${npProject}"]`;
for (const page of [np, np2]) {
  await page.waitForSelector(npBinnedProject);
  await page.waitForFunction(() => document.querySelector('#stack-project')?.textContent === 'First project');
}
check(
  (await np2.locator(`#browser [data-act="stackproject"][data-a="${npProject}"]`).count()) === 0 &&
    (await np2.textContent(npBinnedProject)).includes('24-018 Pier'),
  "she puts Pier in the bin; her second page, which had it open, says it is closed now and opens the hub's other project; both list it in the bin",
);
await np2.click(`${npBinnedProject} [data-act="stackrestoreproject"]`);
for (const page of [np, np2]) await page.waitForSelector(`#browser [data-act="stackproject"][data-a="${npProject}"]`);
check((await np.locator(npBinnedProject).count()) === 0, 'she restores it from the bin, and both pages list it again');
await npContext.close();
await npOther.close();

