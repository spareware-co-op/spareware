console.log("\n   A wall's top and base attached to a floor, on the page");
// Covers: app/tools/architecture/wall-attach.js crates/construct-api/src/cloud/walls/attach.rs
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/attach.rs
//   crates/construct-walls/src/attach.rs crates/construct-regen/src/kernel/layered.rs
//   crates/construct-regen/src/stand_in.rs crates/construct-regen/src/wall_measure/
// Anna has a 2700 mm Concrete 200 wall on Level 1 and a floor over its middle third, 2400 mm up
// (made through the log, where the section before drew its floor). She chooses the wall and uses
// the Modify Wall panel as the other program has it (read in it, 2027, 12 Dec 2026): Attach Top,
// then a click on the floor: the wall's top drops to the floor's underside under it alone, the
// palette reads Top is Attached Yes, and Ben's page builds the same body as the server. Attaching
// again is refused in the server's words in the tool's panel. Detach Top/Base, then a click on the
// floor, detaches it; Attach Base, from the split button's list, raises its base to the floor's top
// there; Detach All detaches everything at once, with no click, and leaves nothing chosen; her undo
// takes that back. She deletes both, so the plan ends as it began.
const atWall = 'W-attach';
const atFloor = 'F-attach';
await anna.evaluate(
  ([wall, floor]) => {
    window.spare.edit('wall.draw', { element: wall, type: 'wall-concrete-200', level: '1', start: ['7000', '-1500'], end: ['10000', '-1500'], height: '2700 mm' });
    window.spare.edit('floor.create', {
      element: floor,
      type: 'floor-concrete-150-screed-50',
      level: '1',
      offset: '2400 mm',
      boundary: { outer: [{ at: ['8000', '-2300'] }, { at: ['9000', '-2300'] }, { at: ['9000', '-700'] }, { at: ['8000', '-700'] }] },
    });
  },
  [atWall, atFloor],
);
for (const page of [anna, ben]) {
  await page.waitForSelector(`g.element[data-id="${atWall}"]`);
  await page.waitForSelector(`g.element[data-id="${atFloor}"]`);
}
const atRecord = (id) => window.spare.elements.get(id)?.el;
check((await ben.evaluate(atRecord, atWall)).recipe.op === 'wall.layered', 'the wall is a layered wall of its type');
const atArea = async () => (await asAnna(`parameters/${atWall}`)).parameters.find((p) => p.id === 'wall.area')?.shown;
const atAreaBefore = await atArea();
console.log(`      its area before: ${atAreaBefore}`);

// Anna chooses it: its tab has the Modify Wall panel's two split buttons.
const atClick = async (x, y) => {
  const at = await onPlan(anna, x, y);
  await anna.mouse.click(at.x, at.y);
};
await atClick(7500, -1500);
const atMain = (act) => `#ribbon .rb-sb [data-act="${act}"]`;
// What a split button's face reads: the words under its icon.
const atFace = async (act) => (await anna.locator(`#ribbon .rb-sb:has([data-act="${act}"])`).textContent()).trim();
await anna.waitForSelector(atMain('stackwallattach'));
check(
  (await anna.locator(atMain('stackwallattach')).getAttribute('data-a')) === 'top' &&
    (await atFace('stackwallattach')) === 'Attach Top' &&
    (await atFace('stackwalldetach')) === 'Detach Top/Base',
  'her wall\'s tab has the Modify Wall panel: Attach Top and Detach Top/Base, each a split button',
);
// Each is a large split button, as the other program's are: its icon runs it and its words, two
// lines of them, open its list, and both fit above the panel's name.
check(
  await anna.evaluate(() => {
    const panel = [...document.querySelectorAll('#ribbon .rb-panel')].find((p) => p.querySelector('.rb-pl')?.textContent === 'Modify Wall');
    const name = panel?.querySelector('.rb-pl')?.getBoundingClientRect();
    const splits = [...(panel?.querySelectorAll('.rb-sb.rb-lg') ?? [])];
    return splits.length === 2 && splits.every((one) => {
      const main = one.querySelector('.rb-main');
      const arrow = one.querySelector('.rb-arrow');
      const words = arrow.querySelector('.rb-l');
      const box = arrow.getBoundingClientRect();
      return main.querySelector('svg') && !main.querySelector('.rb-l') && words && box.bottom <= name.top + 0.5 &&
        words.scrollHeight <= words.clientHeight + 0.5;
    });
  }),
  'each is a large split button whose words and arrow open its list, both fitting above the panel\'s name',
);

// Attach Top, then the floor.
const atPrompt = 'Select the roofs, floors, ceilings, toposolid, or parallel walls to which the selected walls should be attached.';
await anna.click(atMain('stackwallattach'));
await anna.waitForFunction((words) => document.querySelector('#hint')?.textContent.includes(words), atPrompt);
check((await anna.locator(atMain('stackwallattach')).getAttribute('aria-pressed')) === 'true', "the hint asks in the other program's words, the button held down");
await atClick(8500, -2000);
await ben.waitForFunction(([wall, floor]) => window.spare.elements.get(wall)?.el.recipe.args.attached?.top?.includes(floor), [atWall, atFloor]);
pass("a click on the floor attaches the wall's top to it, in Ben's browser too");
await anna.waitForFunction(() => document.querySelector('#hint') && !document.querySelector('#pv-side [data-wall-attach]'));
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="wall.top-attached"]')?.textContent === 'Yes');
check(
  (await anna.locator('#pv-side [data-read-only="wall.base-attached"]').textContent()) === 'No',
  'the tool ends with the wall still chosen, and its palette reads Top is Attached Yes, Base is Attached No',
);
const atAreaTop = await atArea();
console.log(`      its area with its top attached: ${atAreaTop}`);
check(atAreaTop !== atAreaBefore, "its area loses the part above the floor's underside");
await ben.waitForTimeout(1500);
check((await ben.evaluate(() => window.spare.mismatches)).length === 0, "Ben's page builds the attached wall as the server does");

// The same again is refused, in the tool's panel.
await anna.click(atMain('stackwallattach'));
await anna.waitForSelector('#pv-side [data-wall-attach="top"]');
await atClick(8500, -2000);
await anna.waitForFunction(() => /is already attached to/.test(document.querySelector('#pv-side [data-problem="wallattach"]')?.textContent ?? ''));
pass("attaching it again is turned back in the server's words, in the tool's panel");
await anna.keyboard.press('Escape');

// Detach Top/Base, then the floor.
await anna.waitForSelector(atMain('stackwalldetach'));
await anna.click(atMain('stackwalldetach'));
await anna.waitForFunction(() =>
  document.querySelector('#hint')?.textContent.includes('Select the roofs, floors, ceilings, toposolid, or walls from which the selected walls should be detached.'),
);
await atClick(8500, -2000);
await ben.waitForFunction((wall) => !window.spare.elements.get(wall)?.el.recipe.args.attached, atWall);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="wall.top-attached"]')?.textContent === 'No');
pass('Detach Top/Base and a click on the floor detach it; the palette reads Top is Attached No');

// Attach Base, from the split button's list.
await anna.click('#ribbon .rb-sb:has([data-act="stackwallattach"]) .rb-arrow');
await anna.click('.rb-menu [data-act="stackwallattach"][data-a="base"]');
await anna.waitForSelector('#pv-side [data-wall-attach="base"]');
await atClick(8500, -2000);
await ben.waitForFunction(([wall, floor]) => window.spare.elements.get(wall)?.el.recipe.args.attached?.base?.includes(floor), [atWall, atFloor]);
await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="wall.base-attached"]')?.textContent === 'Yes');
await anna.waitForSelector(atMain('stackwallattach'));
check(
  (await anna.locator(atMain('stackwallattach')).getAttribute('data-a')) === 'base' &&
    (await atFace('stackwallattach')) === 'Attach Base',
  "Attach Base from the list attaches its base to the floor's top, and the button's face is now Attach Base",
);
await ben.waitForTimeout(1500);
check((await ben.evaluate(() => window.spare.mismatches)).length === 0, "Ben's page builds the raised base as the server does");

// Detach All: at once, with no click, and nothing left chosen.
await anna.click('#ribbon .rb-sb:has([data-act="stackwalldetach"]) .rb-arrow');
await anna.click('.rb-menu [data-act="stackwalldetachall"]');
await ben.waitForFunction((wall) => !window.spare.elements.get(wall)?.el.recipe.args.attached, atWall);
await anna.waitForFunction(() => !document.querySelector('#ribbon [data-act="stackwallattach"]'));
pass('Detach All detaches it from everything at once, with no click, and leaves nothing chosen');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(([wall, floor]) => window.spare.elements.get(wall)?.el.recipe.args.attached?.base?.includes(floor), [atWall, atFloor]);
pass("Anna's undo puts the base's attachment back");

// The plan ends as it began.
await anna.evaluate(([wall, floor]) => {
  window.spare.edit('element.delete', { element: floor });
  window.spare.edit('element.delete', { element: wall });
}, [atWall, atFloor]);
for (const page of [anna, ben]) {
  await page.waitForFunction(([wall, floor]) => !document.querySelector(`g.element[data-id="${wall}"], g.element[data-id="${floor}"]`), [atWall, atFloor]);
}
pass('she deletes the floor and the wall, and both are gone from both plans');
