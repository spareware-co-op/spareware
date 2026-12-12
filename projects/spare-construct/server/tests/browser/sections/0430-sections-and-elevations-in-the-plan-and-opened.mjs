console.log('\n   Sections and elevations, in the plan and opened');
// Covers: app/tools/views/ server/src/section.rs app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/ app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
//   app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs
// Anna draws a wall in clear ground and puts a door in it, then draws a section across the wall
// through the door with the section tool; Ben sees its mark in his plan, with its name and the side
// it looks to. She turns it round and back from its properties. A second press on a mark opens the
// view: on a server with the geometry kernel both pages draw what the server draws of it, the wall's
// layers cut and filled by material with the opening in them where the door is (the cut stops above
// the door's head), the same bytes in both; on the default build the server says in words that it
// cannot draw. A section along neither axis is made and marked, and the server says in words it is
// not drawn yet. Anna presses the elevation tool once and the four elevations of the building are
// made; one more is made by direction. Ben opens an elevation and both pages draw the same outline.
const svKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
const svHome = async (page) => {
  await page.keyboard.press('Escape');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
};
await svHome(anna);
await svHome(ben);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const svFrom = await onPlan(anna, 7500, 9200);
const svTo = await onPlan(anna, 12500, 9200);
await anna.mouse.click(svFrom.x, svFrom.y);
await anna.mouse.click(svTo.x, svTo.y);
const svWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(svWallOf, svKnown);
const svWall = await ben.evaluate(svWallOf, svKnown);
await anna.keyboard.press('Escape');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
const svWallBox = await box(anna, svWall);
await anna.mouse.click(svWallBox.x + svWallBox.width / 2, svWallBox.y + svWallBox.height / 2);
const svDoorOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.kind === 'door' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(svDoorOf, svKnown);
const svDoor = await ben.evaluate(svDoorOf, svKnown);
await anna.keyboard.press('Escape');
// Where the door stands along the wall, as the page draws it: the section goes through its middle.
const svDoorAt = await ben.evaluate((id) => {
  const piece = window.spare.elements.get(id);
  const { x } = window.spare.elements.get(id).el.placement;
  const { min, max } = piece.shape.bounds;
  return Math.round((x + (min[0] + max[0]) / 2) / 50) * 50;
}, svDoor);
check(svDoorAt > 7500 && svDoorAt < 12500, `Anna's door stands in her wall, its middle at ${svDoorAt} mm along the plan`);

// The section tool, from the View tab: two picks across the wall, through the door.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-rb-body="view"] [data-act="dtool"][data-a="architecture:section"]');
await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
// Each pick as the pointer comes to it: the snap the page marks there, if one is in reach, is where
// the line's end goes; with none, where the pointer is.
const svMarks = [];
for (const [x, y] of [[svDoorAt, 10200], [svDoorAt, 8400]]) {
  const at = await onPlan(anna, x, y);
  await anna.mouse.move(at.x, at.y, { steps: 3 });
  await anna.waitForTimeout(50);
  svMarks.push(await anna.evaluate(() => document.querySelector('#pv-canvas g.snap-mark')?.dataset.at?.split(' ').map(Number) ?? null));
  await anna.mouse.click(at.x, at.y);
}
await anna.keyboard.press('Escape');
const svMark = 'g.secmark[data-kind="section"]';
for (const page of [anna, ben]) await page.waitForSelector(svMark);
const svId = await ben.locator(svMark).first().getAttribute('data-section');
const svListed = async (id) =>
  (await asAnna('views')).find((v) => v.id === id);
const svRecord = await svListed(svId);
// A free click lands where the pointer is, to a part of a pixel (no rounding on the page, piece
// A157): the line's ends are within a pixel of where she aimed.
const svPixel = 1000 / Math.abs((await onPlan(anna, 1000, 0)).x - (await onPlan(anna, 0, 0)).x);
// On the snap marked, exactly, when one was; else within a pixel of the aim.
const svNear = (value, aim, mark) =>
  mark === null ? Math.abs(Number.parseFloat(value) - aim) <= svPixel : Math.round(Number.parseFloat(value) * 6400) === Math.round(mark * 6400);
check(
  svRecord?.kind === 'section' && svRecord.line.look === 'left' && svNear(svRecord.line.from.x, svDoorAt, svMarks[0]?.[0] ?? null) && svNear(svRecord.line.to.y, 8400, svMarks[1]?.[1] ?? null),
  `Anna's section is a view of the model with her line, looking to the left of it, and is in the server's list (from ${svRecord?.line.from.x} across, to ${svRecord?.line.to.y} up; snaps marked ${JSON.stringify(svMarks)}; a pixel is ${svPixel.toFixed(1)} mm)`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mark = page.locator(`g.secmark[data-section="${svId}"]`);
  check(
    (await mark.getAttribute('data-name')) === svRecord.name && (await mark.getAttribute('data-look')) === 'left',
    `${name}'s plan draws the section's mark, named ${svRecord.name}, with its head and its tail`,
  );
  check((await mark.locator('[data-section-head]').count()) === 1 && (await mark.locator('[data-section-tail]').count()) === 1, `${name}'s mark has one head and one tail`);
}
await shot(anna, 'anna-section-mark');

// Anna presses the head once: its properties show; she turns the section round and back.
const svHead = (page, id) => boxOf(page.locator(`g.secmark[data-section="${id}"] [data-section-head]`), "the section's head");
const svAt = await svHead(anna, svId);
await anna.mouse.click(svAt.x + svAt.width / 2, svAt.y + svAt.height / 2);
await anna.waitForSelector(`#pv-side [data-section-palette="${svId}"]`);
await anna.click(`#pv-side [data-act="stacksecflip"]`);
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svId}"][data-look="right"]`);
pass("Anna turns the section round in its properties: both plans draw its arrow to the other side");
await anna.click(`#pv-side [data-act="stacksecflip"]`);
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svId}"][data-look="left"]`);
check((await svListed(svId)).line.look === 'left', 'and back, as the server lists it');
await anna.locator('#pv-side input[data-sec="depth"]').fill('6 m');
await anna.locator('#pv-side input[data-sec="depth"]').press('Enter');
await until(async () => (await svListed(svId)).line.depth, (depth) => depth === '6000 mm', 'the server holds the depth Anna typed');
pass('Anna sets the far clip in its properties; the server holds 6 m');

// Opening: a second press on the head. Each page opens it for itself.
const svOpen = async (page, id) => {
  const at = await svHead(page, id);
  await page.mouse.dblclick(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForFunction((view) => S.view === `sec-${view}`, id);
};
await svOpen(anna, svId);
await svOpen(ben, svId);
const svDrawn = '#pv-canvas g.drawn[data-section-view]';
const svNote = '[data-section-note]';
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${svDrawn} path[data-material]`);
  // The cut wall's own edge at the door's head: the opening's top, a line named for the door's
  // head at 2100 mm (the view's y runs up the sheet and is written negated).
  const headLines = (page) =>
    page.evaluate(
      ([sel, role]) =>
        [...document.querySelectorAll(`${sel} line`)]
          .filter((line) => line.getAttribute('data-role') === role)
          .map((line) => Number(line.getAttribute('y1'))),
      [svDrawn, `tool(${svDoor}).head`],
    );
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const heads = await headLines(page);
    check(
      heads.length > 0 && heads.every((y) => y === -2100),
      `${name}'s section fills the cut wall by material and has the opening in it: the wall's cut has an edge at the door's head, 2100 mm up (${JSON.stringify(heads)})`,
    );
  }
  const svBytes = await Promise.all([anna, ben].map((page) => page.locator(svDrawn).innerHTML()));
  check(svBytes[0] === svBytes[1] && svBytes[0].length > 200, 'both pages draw the same section, the one the server drew');
  await shot(anna, 'anna-section-open');
  await shot(ben, 'ben-section-open');
} else {
  for (const page of [anna, ben]) await page.waitForSelector(svNote);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForFunction((sel) => document.querySelector(sel)?.textContent.includes('without the geometry kernel'), svNote);
    pass(`${name}'s section view says in the server's words that it is not drawn on this build`);
  }
  pass("(the stand-in draws no sections: the kernel's run checks the cut wall and the opening in it)");
}
const svBack = async (page) => {
  await page.click('button.leaf[data-act="view"][data-a="l1"]');
  await page.waitForSelector('g.element[data-id="D-101"] .body');
};
await svBack(anna);
await svBack(ben);

// A section along neither axis is made and marked; opening it, the server says it is not drawn yet.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-rb-body="view"] [data-act="dtool"][data-a="architecture:section"]');
await anna.waitForSelector('#pv-side select[data-key="section-new-look"]');
const svC = await onPlan(anna, svDoorAt - 1500, 10000);
const svD = await onPlan(anna, svDoorAt + 1500, 9600);
await anna.mouse.click(svC.x, svC.y);
await anna.mouse.click(svD.x, svD.y);
await anna.keyboard.press('Escape');
const svSlanted = `${svMark}[data-section]:not([data-section="${svId}"])`;
for (const page of [anna, ben]) await page.waitForSelector(svSlanted);
const svSlantId = await ben.locator(svSlanted).first().getAttribute('data-section');
check(
  (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-y0')) !== (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-y1')) &&
    (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-x0')) !== (await anna.locator(`g.secmark[data-section="${svSlantId}"]`).getAttribute('data-x1')),
  "Anna's second section runs along neither axis, and is marked in both plans",
);
if (withKernel) {
  await svOpen(anna, svSlantId);
  await anna.waitForSelector(svNote);
  await anna.waitForFunction((sel) => document.querySelector(sel)?.textContent.includes('along a grid axis'), svNote);
  pass('opening it, the server says in words that only a line along a grid axis is drawn yet');
  await svBack(anna);
}
const svSlantAt = await svHead(anna, svSlantId);
await anna.mouse.click(svSlantAt.x + svSlantAt.width / 2, svSlantAt.y + svSlantAt.height / 2);
await anna.waitForSelector(`#pv-side [data-section-palette="${svSlantId}"]`);
await anna.click('#pv-side [data-act="stacksecdelete"]');
for (const page of [anna, ben]) await page.waitForSelector(`g.secmark[data-section="${svSlantId}"]`, { state: 'detached' });
pass('Anna deletes it from its properties and it is gone from both plans');

// The elevation tool: one press makes the building's four elevations.
await anna.locator('#ribbon [role="tab"]', { hasText: 'View' }).click();
await anna.click('#ribbon [data-rb-body="view"] [data-act="dtool"][data-a="architecture:elevation"]');
await anna.waitForSelector('#pv-side select[data-key="elevation-new-faces"]');
const svPress = await onPlan(anna, -2000, 3000);
await anna.mouse.click(svPress.x, svPress.y);
const svElevations = 'g.secmark[data-kind="elevation"]';
for (const page of [anna, ben]) await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 4, svElevations);
const svViews = await asAnna('views');
const svNames = svViews.filter((v) => v.kind === 'elevation').map((v) => v.name).sort();
check(
  svNames.join() === 'East elevation,North elevation,South elevation,West elevation' && svViews.filter((v) => v.kind === 'elevation').every((v) => v.line.look === 'left'),
  "one press of Anna's makes the four elevations, each looking at its face, and Ben's plan marks all four",
);
// By direction: the same press with one face chosen.
await anna.locator('#pv-side select[data-key="elevation-new-faces"]').selectOption('east');
await anna.mouse.click(svPress.x, svPress.y);
for (const page of [anna, ben]) await page.waitForFunction((sel) => document.querySelectorAll(sel).length === 5, svElevations);
check(
  (await asAnna('views')).some((v) => v.name === 'East elevation 2'),
  'and one by direction makes one more, named so that no name is taken twice',
);
await anna.keyboard.press('Escape');

// Ben opens the north elevation; Anna opens it too.
const svNorth = svViews.find((v) => v.name === 'North elevation').id;
// An elevation's head can lie off the plan's edge, round the whole building: the project browser's
// list of model views opens it as well.
const svFromList = async (page, id) => {
  await page.evaluate(() => {
    const group = document.querySelector('#browser details[data-k="Views"]');
    if (group) group.open = true;
  });
  await page.locator(`#browser button.leaf[data-act="stackview"][data-a="${id}"]`).click();
  await page.waitForFunction((view) => S.view === `sec-${view}`, id);
};
await svFromList(ben, svNorth);
await svFromList(anna, svNorth);
if (withKernel) {
  for (const page of [anna, ben]) await page.waitForSelector(`${svDrawn} line[data-element]`, { state: 'attached' });
  const outlines = await Promise.all([anna, ben].map((page) => page.locator(svDrawn).innerHTML()));
  check(outlines[0] === outlines[1] && outlines[0].includes('data-role'), 'Ben and Anna draw the same north elevation, outlines of what the server sees');
  await shot(ben, 'ben-elevation-open');
} else {
  for (const page of [anna, ben]) await page.waitForSelector(svNote);
  pass('(the stand-in draws no elevations either)');
}
await svBack(anna);
await svBack(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check((await page.locator('#pv-canvas g.element').count()) > 0, `${name} is back in the plan, with the model's elements drawn again`);
}
