console.log('\n   Tile views and Tab views: the plan and the 3D view side by side');
// Covers: app/core/windows.js app/core/frame.js app/core/plan.js app/core/viewport3d.js app/connect.css
//   app/core/shortcuts.js app/core/registry.js
// construct-standard 01-the-page.md, section 3. Anna opens Level 1's plan and the 3D view and types WT:
// both show side by side, each under its title bar, the active one bordered, and the 3D view is drawn
// at its tile's size. She starts a wall in the plan, presses in the 3D view (it becomes the active view
// and the wall tool keeps the point she clicked), and while the 3D view is active Ben draws a wall that
// her plan beside it shows at once. A press back in the plan only activates it; her next click ends her
// wall, which the 3D view then holds. She opens Level 2: Level 1 shows as its picture, which picks
// nothing and repeats no id of the page; a press on the picture brings Level 1 back. Ctrl+Tab goes to
// the next view. Tabs and title bars say the model and the view when hovered. View > Windows has Tile
// views and Tab views, and Close inactive views closes all but the active one. The choice is kept for
// the next visit. TW puts the views back as tabs.
const wvFrame = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
const wvType = async (letters) => {
  await anna.evaluate(() => document.activeElement?.blur());
  await anna.keyboard.type(letters);
};
const wvLevel1 = await anna.evaluate(() => VIEWS.l1.name);
// The view each page has open when this section starts (the one after works in the model view the
// section before leaves open): put back at the end, since Close inactive views closes it here.
const wvViews = await asAnna('views');
const wvFound = [];
for (const page of [anna, ben]) {
  const view = await page.evaluate(() => window.spare.openView ?? null);
  wvFound.push([page, view, wvViews.find((v) => v.id === view)?.name ?? null]);
}
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
  await page.click('button.leaf[data-act="view"][data-a="l1"]');
  await page.waitForFunction(() => S.screen === 'plan' && S.view === 'l1');
  await page.evaluate(() => {
    select(null);
    ACT.vcloseothers();
  });
}
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForSelector('#iso-canvas canvas');
await anna.click('#vtabs button[data-act="vtab"][data-a="plan:l1"]');
await anna.waitForFunction(() => S.screen === 'plan' && S.view === 'l1');
check((await anna.locator('#main.tiled').count()) === 0, 'two views open, as tabs: one is shown at a time');
await wvType('wt');
await anna.waitForSelector('#main.tiled');
await wvFrame(anna);
const wvPlanBox = await boxOf(anna.locator('#sc-plan'), 'the plan tile');
const wv3dBox = await boxOf(anna.locator('#sc-3d'), 'the 3D tile');
check(
  wv3dBox.x >= wvPlanBox.x + wvPlanBox.width - 1 && Math.abs(wv3dBox.y - wvPlanBox.y) <= 1 && Math.abs(wv3dBox.height - wvPlanBox.height) <= 1,
  `WT tiles the plan and the 3D view side by side (${Math.round(wvPlanBox.width)} and ${Math.round(wv3dBox.width)} px wide)`,
);
check(
  (await anna.locator('.views.tiled > .tile-bar').count()) === 2 &&
    (await anna.locator('.views.tiled > .tile-bar.tile-on').getAttribute('data-tile')) === 'plan:l1' &&
    (await anna.locator('#sc-plan.tile-on').count()) === 1,
  'each under its title bar, the plan the active view, bordered',
);
const wvCanvas = await until(
  () =>
    anna.evaluate(() => {
      const box = document.querySelector('#iso-canvas').getBoundingClientRect();
      const canvas = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
      return { shown: window.spare.three.stats().shown, box: [box.width, box.height], canvas: [canvas.width, canvas.height] };
    }),
  (now) => now.shown && Math.abs(now.box[0] - now.canvas[0]) <= 1 && Math.abs(now.box[1] - now.canvas[1]) <= 1,
  'the 3D view takes its tile',
);
check(wvCanvas.shown, `the 3D view is shown beside the plan, drawn at its tile's size (${JSON.stringify(wvCanvas)})`);
await shot(anna, 'anna-views-tiled');

// A wall started in the plan; a press in the 3D view makes it the active view, the wall tool kept.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForFunction(() => S.tool === 'wall');
const wvOnPlan = (x, y) =>
  anna.evaluate(
    ([mx, my]) => {
      const at = new DOMPoint(mx, my).matrixTransform(document.querySelector('#pv-canvas > svg.dw').getScreenCTM());
      return [at.x, at.y];
    },
    [x, y],
  );
const wvBefore = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.mouse.click(...(await wvOnPlan(2500, 7500)));
await anna.waitForFunction(() => Boolean(S.pend));
const wvPend = await anna.evaluate(() => JSON.stringify(S.pend));
await anna.mouse.click(wv3dBox.x + wv3dBox.width / 2, wv3dBox.y + wv3dBox.height / 2);
await anna.waitForFunction(() => S.screen === '3d');
check(
  (await anna.evaluate((pend) => S.tool === 'wall' && JSON.stringify(S.pend) === pend && window.spare.pending.length === 0, wvPend)) &&
    (await anna.locator('#sc-3d.tile-on').count()) === 1 &&
    (await anna.locator('#sc-plan.on').count()) === 1,
  'a press in the 3D view makes it the active view, the plan still beside it, and the wall tool keeps the point clicked',
);
// Ben draws a wall: Anna's plan, beside her active 3D view, shows it at once.
await ben.evaluate(() =>
  window.spare.edit('wall.draw', { element: 'WV-ben', type: 'wall-concrete-200', level: '1', start: ['2000', '9000'], end: ['5000', '9000'], height: '2700 mm' }),
);
await anna.waitForSelector('#pv-canvas g.element[data-id="WV-ben"]', { state: 'attached' });
check((await anna.evaluate(() => S.screen === '3d')), "Ben's wall shows in Anna's plan while her 3D view is the active one");
await anna.waitForFunction(() => window.spare.three.store.has('WV-ben'), null, { timeout: 30000 });
pass('and in her 3D view');
// A press back in the plan only activates it; her next click there ends her wall.
await anna.mouse.click(wvPlanBox.x + wvPlanBox.width * 0.9, wvPlanBox.y + wvPlanBox.height * 0.9);
await anna.waitForFunction(() => S.screen === 'plan');
check(
  (await anna.evaluate((pend) => S.tool === 'wall' && JSON.stringify(S.pend) === pend && window.spare.pending.length === 0, wvPend)),
  'a press back in the plan only makes it the active view: the wall waits for its end',
);
const wvEnd = await wvOnPlan(5500, 7500);
// What the server says to Anna's page from the click that ends her wall, kept to say why if no wall comes.
await anna.evaluate(() => {
  const socket = window.spare.socket;
  const heard = socket.onmessage;
  window.wvHeard = [];
  socket.onmessage = (event) => {
    // Each entry in short (its seq, author, command and the pieces it changed, "-gone" for one it
    // took away); anything else cut to 300 characters.
    let said = String(event.data).slice(0, 300);
    try {
      const got = JSON.parse(event.data);
      if (got.t === 'entry') {
        const { seq, author, cmd, changes = [] } = got.entry;
        said = `${seq} ${author} ${cmd} ${changes.map((c) => `${c.piece}${c.after ? '' : '-gone'}`).join(',')}`;
      }
    } catch {
      // not JSON: kept as cut
    }
    if (window.wvHeard.length < 80) window.wvHeard.push(said);
    return heard.call(socket, event);
  };
});
await anna.mouse.click(...wvEnd);
// What the wall tool holds once the click is heard: the wall is sent, or why not.
let wvEnded = null;
for (let tries = 0; tries < 40; tries += 1) {
  wvEnded = await anna.evaluate(([x, y]) => {
    const under = document.elementFromPoint(x, y);
    return {
      pend: S.pend,
      points: window.spare.wallTool?.points ?? null,
      tool: S.tool,
      screen: S.screen,
      pending: window.spare.pending.length,
      sentId: window.spare.pending.find((edit) => edit.cmd === 'wall.draw')?.args.element ?? null,
      problem: document.querySelector('[data-problem="wall-draw"]')?.textContent ?? '',
      under: under ? `${under.localName}#${under.id}.${String(under.className?.baseVal ?? under.className)}` : null,
    };
  }, wvEnd);
  if (!wvEnded.pend) break;
  await anna.waitForTimeout(250);
}
check(!wvEnded.pend && wvEnded.problem === '', `the click in the plan ends Anna's wall and sends it (${JSON.stringify(wvEnded)})`);
// A wall comes back built some seconds after the server takes it on a slow runner (5 s seen): waited
// for as other sections wait for a wall.
const wvWall = await anna
  .waitForFunction(
    (before) => [...window.spare.elements.keys()].find((id) => !before.includes(id) && id !== 'WV-ben' && window.spare.elements.get(id).el.kind === 'wall') ?? null,
    wvBefore,
    { timeout: 30000 },
  )
  .then((found) => found.jsonValue())
  .catch(async (error) => {
  const said = await anna.evaluate(() => ({
    connected: window.spare.connected,
    head: window.spare.head,
    pending: window.spare.pending.map(({ counter, base, cmd, args }) => ({ counter, base, cmd, args })),
    problems: [...window.spare.problems],
    heard: window.wvHeard,
  }));
  console.log(`      what Anna's page holds and heard after the click that ends her wall: ${JSON.stringify(said).slice(0, 6000)}`);
  throw error;
});
await anna.waitForFunction((id) => window.spare.three.store.has(id), wvWall, { timeout: 30000 });
pass("Anna's wall, started in the plan and finished after the 3D view was active, is in the 3D view beside it");
await shot(anna, 'anna-views-wall-in-3d');
await anna.keyboard.press('Escape');
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw');
// What the server says to Anna's page from her undo click, kept to say why if her wall stays.
const wvUndoing = await anna.evaluate((wall) => {
  // What was heard from the end click to here, then the undo's own.
  window.wvBefore = window.wvHeard;
  window.wvHeard = [];
  return { undo: window.spare.steps.undo, wall: { seq: window.spare.elements.get(wall)?.seq ?? null }, before: window.wvBefore };
}, wvWall);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction((id) => !window.spare.elements.has(id), wvWall, { timeout: 30000 }).catch(async (error) => {
  const said = await anna.evaluate(() => ({
    heard: window.wvHeard,
    connected: window.spare.connected,
    head: window.spare.head,
    steps: window.spare.steps,
    pending: window.spare.pending.map(({ counter, base, cmd, args }) => ({ counter, base, cmd, args })),
    problems: [...window.spare.problems],
  }));
  throw new Error(
    `FAILED: Anna's undo takes her wall ${wvWall} away (${error.message.split('\n')[0]}; the undo shown when she clicked ${JSON.stringify(wvUndoing)}; her page then heard and holds ${JSON.stringify(said).slice(0, 8000)})`,
  );
});
await ben.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw');
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction(() => !window.spare.elements.has('WV-ben'));

// Level 2 opened: Level 1 is its picture, which picks nothing; a press on it brings Level 1 back.
await anna.click('button.leaf[data-act="view"][data-a="l2"]');
await anna.waitForFunction(() => S.screen === 'plan' && S.view === 'l2');
await anna.waitForSelector('.views.tiled > .vpic[data-tile="plan:l1"] svg');
const wvPicture = await anna.evaluate(() => {
  const picture = document.querySelector('.views.tiled > .vpic[data-tile="plan:l1"]');
  // The picture's ids, each of which must be nowhere else on the page. (The page itself holds one id
  // twice, outside this: the properties palette's "stack-log", drawn beside the plan and the 3D view.)
  const ids = [...picture.querySelectorAll('[id]')].map((node) => node.id);
  return {
    tiles: document.querySelectorAll('.views.tiled > .tile-bar').length,
    picks: picture.querySelectorAll('[data-id], [data-act]').length,
    lines: picture.querySelectorAll('svg *').length,
    ids: ids.length,
    twice: ids.filter((id) => document.querySelectorAll(`[id="${CSS.escape(id)}"]`).length !== 1),
  };
});
check(
  wvPicture.tiles === 3 && wvPicture.picks === 0 && wvPicture.lines > 0 && wvPicture.twice.length === 0,
  `Level 2 opened: three tiles, Level 1 shown as its picture, which picks nothing and repeats no id of the page (${JSON.stringify(wvPicture)})`,
);
await shot(anna, 'anna-views-three-tiles');
await anna.click('.views.tiled > .vpic[data-tile="plan:l1"]');
await anna.waitForFunction(() => S.screen === 'plan' && S.view === 'l1');
await anna.waitForSelector('.views.tiled > .vpic[data-tile="plan:l2"]');
pass('a press on the picture of Level 1 makes it the active view, and Level 2 is a picture now');

// Ctrl+Tab goes to the next view, Ctrl+Shift+Tab back.
const wvOrder = await anna.evaluate(() => [...OPEN]);
await anna.keyboard.press('Control+Tab');
await anna.waitForFunction((next) => curView() === next, wvOrder[(wvOrder.indexOf('plan:l1') + 1) % wvOrder.length]);
await anna.keyboard.press('Control+Shift+Tab');
await anna.waitForFunction(() => curView() === 'plan:l1');
pass('Ctrl+Tab goes to the next view and Ctrl+Shift+Tab back');

// Hovered, a title bar says the model and the view.
const wvModel = await anna.evaluate(() => window.spare.model?.name);
check(
  (await anna.locator('.views.tiled > .tile-bar[data-tile="plan:l1"]').getAttribute('title')) === `${wvModel} : ${wvLevel1}`,
  `a title bar says the model and the view when hovered ("${wvModel} : ${wvLevel1}")`,
);

// View > Windows: Tab views and Tile views, and Close inactive views.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-act="stacktabs"]');
await anna.waitForSelector('#main.tiled', { state: 'detached' });
check(
  (await anna.locator('#vtabs button[data-act="vtab"][data-a="plan:l1"]').getAttribute('title')) === `${wvModel} : ${wvLevel1}` &&
    (await anna.evaluate(() => [...document.querySelectorAll('.views > .screen.on')].map((s) => s.id).join())) === 'sc-plan',
  'Tab views on View > Windows puts the views back as tabs, one shown, each tab saying the model and the view',
);
await anna.click('#ribbon [data-act="stacktile"]');
await anna.waitForSelector('#main.tiled');
check((await anna.evaluate(() => localStorage.getItem('sw-windows:construct'))) === 'tiled', 'Tile views tiles them again, and the choice is kept for the next visit');

// A narrow window (640 px wide or less) keeps the views as tabs, Tile views on; wide again, they tile.
const wvSize = anna.viewportSize();
await anna.setViewportSize({ width: 600, height: wvSize.height });
await anna.waitForSelector('#main.tiled', { state: 'detached' });
check(
  (await anna.evaluate(() => localStorage.getItem('sw-windows:construct'))) === 'tiled' &&
    (await anna.evaluate(() => [...document.querySelectorAll('.views > .screen.on')].length)) === 1,
  'a window 600 px wide shows the views as tabs, one at a time, though Tile views stays on',
);
await anna.setViewportSize(wvSize);
await anna.waitForSelector('#main.tiled');
pass('wide again, the views are tiled again');

// A press that activates a view and never ends in a click (here one the page is sent alone, as a
// press dragged off the window leaves it) does not take the next click made from the keyboard.
await anna.evaluate(() => {
  const tile = document.querySelector('.views.tiled > .screen.tile:not(.tile-on)');
  tile.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, composed: true, cancelable: true, button: 0, isPrimary: true, pointerId: 7 }));
  tile.dispatchEvent(new PointerEvent('pointercancel', { bubbles: true, composed: true, pointerId: 7 }));
});
await anna.locator('#ribbon [data-act="stacktabs"]').focus();
await anna.keyboard.press('Enter');
await anna.waitForSelector('#main.tiled', { state: 'detached', timeout: 15000 }).catch(async () => {
  throw new Error(`FAILED: Enter on Tab views after a press with no click runs it (the page still tiles: ${await anna.locator('#main.tiled').count()})`);
});
pass('Enter on Tab views runs it, after a press on an inactive view that ended with no click');
await anna.click('#ribbon [data-act="stacktile"]');
await anna.waitForSelector('#main.tiled');
await anna.click('.views.tiled > .tile-bar[data-tile="plan:l1"] button[data-act="stackvwin"]');
await anna.waitForFunction(() => curView() === 'plan:l1');
await anna.click('#ribbon [data-act="vcloseothers"]');
await anna.waitForFunction(() => OPEN.length === 1 && OPEN[0] === 'plan:l1');
check((await anna.locator('.views.tiled > .tile-bar').count()) === 1, 'Close inactive views leaves the active view alone, filling the area');
// A greyed button runs nothing: the ribbon draws it with no command.
await anna.waitForSelector('#ribbon [data-tl="Close inactive views"][aria-disabled="true"]', { state: 'attached' });
check((await anna.locator('#ribbon [data-act="vcloseothers"]').count()) === 0, 'and Close inactive views is greyed with one view open');

// TW puts the views back as tabs, as they were found.
await wvType('tw');
await anna.waitForSelector('#main.tiled', { state: 'detached' });
check((await anna.evaluate(() => localStorage.getItem('sw-windows:construct'))) === 'tabs', 'TW puts the views back as tabs');
for (const [page, view, name] of wvFound) {
  if (!view) continue;
  await page.click(`#browser [data-act="stackview"]:has(span:text-is(${JSON.stringify(name)}))`);
  await page.waitForFunction((v) => window.spare.openView === v, view);
}
