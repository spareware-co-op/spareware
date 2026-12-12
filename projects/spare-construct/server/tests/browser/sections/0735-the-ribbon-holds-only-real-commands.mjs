console.log('\n   The ribbon holds only real commands');
// Covers: app/core/ribbon.js app/core/ribbon-check.js app/core/works.js app/core/frame.js
//   app/core/plan.js app/core/registry.js app/tools/modify/common.js app/tools/views/sectionview.js
//   app/tools/architecture/area.js app/tools/architecture/dimension.js app/tools/architecture/grid.js
//   app/tools/architecture/floor.js app/tools/architecture/roof.js app/tools/architecture/opening.js
//   app/tools/annotate/text.js app/tools/project/views.js demo/workshop/js/ui.js
//   crates/construct-api/src/cloud/views.rs
// Every entry of the live ribbon runs a command that the page and its server carry out (plan job
// 25.22, piece A154): none is the mock-up's, none is a stub, and none is greyed out in every state a
// person can reach. The page's own check (window.spare.ribbonUnbacked(), core/ribbon-check.js, whose
// rules check_ribbon_real.mjs tries) names any entry that runs nothing here. Anna's ribbon is asked
// with nothing selected; with each tool on the ribbon taken up by its own button, and put down again;
// with a wall, a door, a grid, a dimension and a detail line selected in the auto deck plan, and a
// spot and a section in the spot deck plan; with a step to redo; in the 3D view; and on Workshop's
// tabs with a feature rolled back, a step to undo and to redo, and a drawing. What it shows in each
// (window.spare.ribbonEntries()) is kept, and no entry is greyed out in all of them. The Build panel
// has one Component button, the tool's, with no menu of doors, and no Window button (no window tool
// yet); no entry shows or hides a category (that is the view's Visibility, on the View tab), and once
// a tool is put down no tool button stays pressed. Grids follow the open view's Visibility: hidden in
// one plan, they are drawn in a second plan of the same level, made with the project browser's Make
// plan.
const { alwaysDisabled } = await import(new URL('../../../app/core/ribbon-check.js', import.meta.url).href);
const ribbonLeft = (page) => page.evaluate(() => window.spare.ribbonUnbacked());
// What the ribbon showed in each state the section took Anna's page through, greyed out or not.
const ribbonSeen = [];
const ribbonSays = async (page, when) => {
  const left = await ribbonLeft(page);
  check(left.length === 0, `${when}, every entry of the ribbon runs something real (${left.join('; ')})`);
  ribbonSeen.push(await page.evaluate(() => window.spare.ribbonEntries()));
};
// The section works in the auto deck plan the auto dimensions section made; a section put between
// them may leave another view open, so each page opens it here.
for (const page of [anna, ben]) {
  if (await page.evaluate((view) => window.spare.openView === view, adPlan)) continue;
  await page.click(`#browser [data-act="stackview"]:has(span:text-is("Auto deck plan"))`);
  await page.waitForFunction((view) => window.spare.openView === view && Array.isArray(window.spare.dimensions?.list), adPlan);
}
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await ribbonSays(anna, 'with nothing selected in a plan');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await shot(anna, 'anna-ribbon-architecture');
const ribbonBuild = await anna.evaluate(() =>
  RB.cfg.tabs
    .find((tab) => tab.id === 'arch')
    .panels.find((panel) => panel.label === 'Build')
    .items.flatMap((item) => item.stack ?? [item])
    .map((item) => ({ label: item.label, act: item.act, a: item.a, menu: Boolean(item.menu) })),
);
const ribbonComponents = ribbonBuild.filter((item) => item.label === 'Component');
check(
  ribbonComponents.length === 1 && ribbonComponents[0].a === 'architecture:component' && !ribbonBuild.some((item) => item.menu || item.a === 'architecture:window'),
  `the Build panel has one Component button, the tool's, no menu of doors and no Window button (${ribbonBuild.map((item) => item.label).join(', ')})`,
);
check((await anna.locator('#ribbon [data-act="vcat"], #qat [data-act="vcat"]').count()) === 0, 'no ribbon entry shows or hides a category');
// Each tool button on each tab that shows it (the dimension tool is on Annotate and on Modify), taken
// up and put down; the tool's own tab is asked while it is up. Each button is found by its tab.
const ribbonToolButtons = await anna.evaluate(() =>
  [...document.querySelectorAll('#ribbon .rb-body:not(.ctx) [data-act="dtool"]')].map((button) => [button.closest('[data-rb-body]').dataset.rbBody, button.dataset.a]),
);
const ribbonTools = [...new Set(ribbonToolButtons.map(([, a]) => a))];
check(ribbonTools.includes('architecture:wall') && ribbonTools.includes('architecture:grid') && ribbonTools.length >= 20, `the ribbon shows the tools (${ribbonTools.join(', ')})`);
const ribbonSwept = await anna.evaluate(async (buttons) => {
  const out = [];
  const seen = [];
  for (const [tab, a] of buttons) {
    document.querySelector(`#ribbon [data-rb-body="${tab}"] [data-act="dtool"][data-a="${a}"]`).click();
    await new Promise(requestAnimationFrame);
    const left = window.spare.ribbonUnbacked();
    seen.push(window.spare.ribbonEntries());
    ACT.seltool();
    await new Promise(requestAnimationFrame);
    const pressed = [...document.querySelectorAll('#ribbon [data-act="dtool"][aria-pressed="true"]')].map((button) => button.dataset.a);
    if (left.length || pressed.length) out.push({ tab, a, left, pressed });
  }
  return { out, seen };
}, ribbonToolButtons);
ribbonSeen.push(...ribbonSwept.seen);
check(ribbonSwept.out.length === 0, `with each tool taken up, its tab runs only real commands, and put down, no tool button stays pressed (${JSON.stringify(ribbonSwept.out)})`);
// Each kind's own Modify tab, selected: a wall, a door, a grid, a dimension and a detail line in the
// auto deck plan (Anna draws the line with the Detail Line tool), then a spot and a section in the
// spot deck plan.
const ribbonPicked = async (id, tab, what) => {
  await anna.evaluate((one) => select(one), id);
  // Diagnostic (main, 7 Dec, A132's red): on a timeout, print what the page holds, then fail as before.
  try {
    await anna.waitForFunction(([one, label]) => S.sel === one && RB.cfg.contextual.some((t) => t.id === 'sel' && t.label === label), [id, tab]);
  } catch (err) {
    const seen = await anna.evaluate((one) => ({
      sel: S.sel, tool: S.tool ?? null, openView: window.spare.openView, level: window.spare.planLevel?.id ?? null,
      contextual: RB.cfg.contextual.map((t) => [t.id, t.label]), drawn: !!document.querySelector(`#pv-canvas [data-id="${one}"]`),
      held: typeof C !== 'undefined' && C.elements ? C.elements.has(one) : 'no C', pending: window.spare.pending.length,
    }), id);
    console.log(`      DIAGNOSTIC ${what}: ${JSON.stringify(seen)}`);
    throw err;
  }
  await ribbonSays(anna, `with ${what} selected`);
  await anna.evaluate(() => select(null));
};
await ribbonPicked('W-ad', 'Walls', 'a wall');
await ribbonPicked('D-ad', 'Doors', 'a door');
const ribbonGrid = await anna.evaluate((own) => document.querySelector(own)?.dataset.datum ?? null, ownGrids);
check(ribbonGrid !== null, 'the auto deck plan draws a grid of the model');
await ribbonPicked(ribbonGrid, 'Grids', 'a grid');
const ribbonDim = await anna.evaluate(() => window.spare.dimensions.list[0]?.id ?? null);
check(ribbonDim !== null, 'the auto deck plan holds a dimension');
await ribbonPicked(ribbonDim, 'Dimensions', 'a dimension');
const ribbonLines = async () => (await dtList(adPlan)).lines;
const ribbonLinesBefore = (await ribbonLines()).length;
await dtTool(anna, 'detail-line');
await clickModel(anna, ...adEmpty[0]);
await clickModel(anna, ...adEmpty[1]);
const ribbonLine = (await until(ribbonLines, (lines) => lines.length === ribbonLinesBefore + 1, 'the detail line Anna draws in the auto deck plan is listed')).at(-1).id;
await dtLeave(anna);
await anna.waitForFunction((id) => window.spare.detail?.listing?.lines?.some((line) => line.id === id), ribbonLine);
await ribbonPicked(ribbonLine, 'Detail', 'a detail line');
await anna.click(slLeaf('Spot deck plan'));
await anna.waitForFunction((view) => window.spare.openView === view && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slPlan);
const ribbonSpot = (await slListed(slPlan)).spots[0]?.id ?? null;
check(ribbonSpot !== null, 'the spot deck plan holds a spot');
await ribbonPicked(ribbonSpot, 'Spot', 'a spot');
await ribbonPicked(slSection, 'Sections', 'a section');
await anna.click(`#browser [data-act="stackview"]:has(span:text-is("Auto deck plan"))`);
await anna.waitForFunction((view) => window.spare.openView === view, adPlan);
// Grids are shown or hidden by the open view's own Visibility (View > Graphics), the rule every
// category follows, never by a switch on the ribbon. Anna makes a second plan of the auto deck with
// the project browser's Make plan and hides the Grids category in the first: its grids go from that
// plan in both pages, and the second plan still draws them. Shown again, they come back.
const gridsDrawn = (page) => page.locator('#pv-canvas g.datum[data-kind="grid"]').count();
const gridsGone = (page, gone) =>
  page.waitForFunction((none) => (document.querySelectorAll('#pv-canvas g.datum[data-kind="grid"]').length === 0) === none, gone);
const gridsCategory = async (shown) => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
  await anna.click('#ribbon [data-act="stackviewgraphics"]');
  await anna.waitForSelector('#stack-manage [data-key="gfx-category"]');
  await anna.locator('#stack-manage [data-key="gfx-category"]').selectOption('3700');
  await anna.waitForFunction(() => window.spare.manage?.category === 3700 && Boolean(document.querySelector('#stack-manage [data-key="gfx-drawn"]')));
  await anna.locator('#stack-manage [data-key="gfx-drawn"]').setChecked(shown);
  // The list of views leaves `hidden` out when the view hides nothing.
  await until(() => asAnna('views'), (all) => (all.find((v) => v.id === adPlan)?.hidden ?? []).includes(3700) === !shown, `the auto deck plan ${shown ? 'shows' : 'hides'} grids`);
  await anna.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await anna.waitForSelector('#dlg', { state: 'hidden' });
};
check((await gridsDrawn(anna)) > 0 && (await gridsDrawn(ben)) > 0, 'the auto deck plan draws its grids in both pages');
await anna.locator('#browser [data-key="new-view-name"]').fill('Auto deck plan 2');
await anna.locator('#browser [data-key="new-view-level"]').selectOption(adLevel.level);
await anna.locator('#browser [data-act="stacknewview"]').click();
const adPlan2 = (await until(() => asAnna('views'), (all) => all.some((v) => v.name === 'Auto deck plan 2'), "the auto deck's second plan is made")).find((v) => v.name === 'Auto deck plan 2');
check(adPlan2.level === adLevel.level && adPlan2.kind === 'floor_plan', `Make plan makes a plan of the auto deck (${JSON.stringify(adPlan2)})`);
await gridsCategory(false);
await gridsGone(anna, true);
await gridsGone(ben, true);
pass('the Grids category hidden in the auto deck plan, its grids are drawn in neither page');
await anna.click('#browser [data-act="stackview"]:has(span:text-is("Auto deck plan 2"))');
await anna.waitForFunction((view) => window.spare.openView === view, adPlan2.id);
await gridsGone(anna, false);
pass('a second plan of the same level, whose Visibility hides nothing, draws them');
await anna.click('#browser [data-act="stackview"]:has(span:text-is("Auto deck plan"))');
await anna.waitForFunction((view) => window.spare.openView === view, adPlan);
await gridsGone(anna, true);
await gridsCategory(true);
await gridsGone(anna, false);
await gridsGone(ben, false);
pass('shown again in the auto deck plan, its grids come back in both pages');
// Redo waits for a step undone: Anna undoes her last step and the ribbon is asked with Redo live;
// her redo puts the step back.
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => Boolean(window.spare.steps?.redo) && RB.cfg.quick.some((item) => item.act === 'stackredo' && !item.disabled));
await ribbonSays(anna, 'with a step to redo');
await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => !window.spare.steps?.redo);
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForFunction(() => S.screen === '3d' && Boolean(document.querySelector('#iso-canvas canvas')));
await ribbonSays(anna, 'in the 3D view');
await anna.click('#b-disc');
await anna.click('#disc-menu [data-a="workshop"]');
await anna.waitForFunction(() => window.spare.workshop?.state().loaded && RB.cfg.tabs.some((tab) => tab.id === 'ws-asm'));
await ribbonSays(anna, 'on Workshop’s tabs');
// Workshop's greyed-out entries each wait for a state a person reaches: a feature rolled back (Roll
// forward), a change made (Undo), a change undone (Redo), a drawing on the sheet (Save as SVG).
const wsPress = async (tab, label) => {
  await anna.locator('#ribbon [role="tab"]', { hasText: tab }).click();
  await anna.locator(`#ribbon [aria-label="${label}"]`).first().click();
};
const wsLive = (label) => anna.waitForFunction((name) => window.spare.ribbonEntries().some((entry) => entry.name.endsWith(` > ${name}`) && !entry.disabled), label);
await wsPress('Part', 'Roll back');
await wsLive('Roll forward');
await ribbonSays(anna, 'on Workshop’s tabs with a feature rolled back');
await wsPress('Part', 'Roll forward');
await wsLive('Undo');
await ribbonSays(anna, 'on Workshop’s tabs with a change to undo');
await anna.locator('#qat [aria-label="Undo"]').click();
await wsLive('Redo');
await ribbonSays(anna, 'on Workshop’s tabs with a change to redo');
await anna.locator('#qat [aria-label="Redo"]').click();
// Workshop's own state is its frame's (WSF); window.spare.workshop is the model's link to it.
await anna.waitForFunction(() => WSF()?.state().redo === false);
await wsPress('Drawing', 'Part drawing');
await wsLive('Save as SVG');
await ribbonSays(anna, 'on Workshop’s drawing');
await wsPress('Part', 'Fit');
await anna.waitForFunction(() => WSF()?.state().mode === 'part');
const ribbonGreyed = alwaysDisabled(ribbonSeen);
check(ribbonGreyed.length === 0, `no entry is greyed out in all ${ribbonSeen.length} states the page was taken through (${ribbonGreyed.join('; ')})`);
await anna.click('#b-disc');
await anna.click('#disc-menu [data-a="architecture"]');
await anna.waitForFunction(() => DISC === 'architecture' && RB.cfg.tabs.some((tab) => tab.id === 'arch'));

