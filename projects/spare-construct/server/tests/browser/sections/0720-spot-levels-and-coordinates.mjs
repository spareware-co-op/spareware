console.log('\n   Spot levels and coordinates');
// Covers: app/tools/annotate/spot.js server/src/spots.rs crates/construct-dimensions/
//   crates/construct-api/src/cloud/spots.rs app/tools/views/sectionview.js app/tools/project/views.js
//   crates/construct-views/ crates/construct-api/src/cloud/views.rs crates/construct-slabs/
//   crates/construct-api/src/cloud/floors.rs crates/construct-api/src/cloud/levels.rs
// Anna makes a level of her own (the spot deck, 30 m up, so its plan is clear ground whatever the
// sections before drew), its plan, and a floor on it; both pages open that plan. With the Spot
// Elevation tool she clicks the floor: the server lists the spot at her point, reading the floor's
// top from the project datum (+30000 mm, exactly), and the words beside the mark in both pages are
// the server's. She picks it and has it read from the spot deck instead (0 mm), moves it by its
// typed point, and a point off the floor is refused in the server's words. She deletes the floor:
// both pages say, in the server's words, that the spot has no host, and her undo brings the value
// back. With the Spot Coordinate tool she clicks the floor: north and east read from the model's
// origin until she sets the survey point in the tool's options, and then from it. With the floor
// deleted again the coordinate keeps its north and east, and both pages and her palette write the
// server's warning with them; her undo puts the floor back. She makes a
// section across the floor and both pages open it: with the spot elevation armed from the Annotate
// tab she places one by the floor and a place across the drawing, the server stands it on the
// floor's top behind that place, and both pages draw it (on a server with the geometry kernel, on
// the floor the server's drawing cuts). With the floor deleted under it, both pages still draw it at
// its place across with the server's warning, and a press picks it for Delete; her undos put it and
// the floor back, and one more takes it away in both. Delete removes the plan's spot elevation, and
// her undo puts it back. A first listing answered before an edit reaches the page is asked again
// (Ben's first ask is held while Anna lifts the floor). Ben only watches, so no claim of his is in
// her way.
const slLevel = { level: 'SL-L', name: 'Spot deck', elevation: '30000 mm' };
const slPlan = 'VP-sl';
const slSection = 'VS-sl';
const slLeaf = (name) => `#browser [data-act="stackview"]:has(span:text-is("${name}"))`;
const slListed = (view) => asAnna(`views/${view}/spots`);
// A stored length, `length:q0:<steps>`, in steps.
const slSteps = (text) => Number(String(text).split(':').pop());
// Waits until the spots the page holds satisfy a test, written as the source of a function of the
// listing (it is read in the page).
const slHeld = (page, source) =>
  page.waitForFunction((test) => {
    const held = window.spare.spots?.listing;
    // eslint-disable-next-line no-eval
    return Boolean(held) && eval(test)(held);
  }, source);
const slWords = (page, id) => page.locator(`#pv-canvas g.spot-mark[data-spot="${id}"] text[data-spot-words]`).allTextContents();
const slLeave = async (page) => {
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
};
// A point of the floor, in the model, where a press reaches the floor itself (a grid or a mark
// drawn over it would take the press): the first of a few, tried through the page's own drawing.
const slOnFloor = (page, floor) =>
  page.evaluate((id) => {
    const svg = document.querySelector('#pv-canvas svg');
    for (const y of [3500, 3000, 4000, 2500, 4500]) {
      for (const x of [4000, 3000, 5000, 2500, 5500]) {
        const point = svg.createSVGPoint();
        point.x = x;
        point.y = y;
        const at = point.matrixTransform(svg.getScreenCTM());
        if (document.elementFromPoint(at.x, at.y)?.closest('g.element')?.dataset.id === id) return [x, y];
      }
    }
    return null;
  }, floor);

// Each page back on the Architecture ribbon, whatever plan it shows.
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
}
await anna.evaluate((args) => window.spare.edit('level.create', args), slLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === slLevel.level), 'the spot deck level is made');
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Spot deck plan', level }),
  [slPlan, slLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === slPlan), "the spot deck's plan is made");
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot deck plan'));
  await page.waitForFunction((view) => window.spare.openView === view && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slPlan);
}
check((await slListed(slPlan)).spots.length === 0, 'the spot deck plan holds no spots to begin with');
await anna.evaluate((level) => {
  const at = (id, x, y) => ({ id, at: [`${x}`, `${y}`] });
  const corners = [at('a', 2000, 2000), at('b', 6000, 2000), at('c', 6000, 5000), at('d', 2000, 5000)];
  window.spare.edit('floor.create', { element: 'F-sl', type: 'floor-concrete-200', level, boundary: { outer: corners } });
}, slLevel.level);
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="F-sl"] .body');
await anna.waitForFunction(() => window.spare.pending.length === 0);
const slAt = await slOnFloor(anna, 'F-sl');
check(slAt !== null, `a press at ${JSON.stringify(slAt)} in Anna's plan reaches her floor`);

// The Spot Elevation tool: a click on the floor.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:spot-elevation"]').click();
await anna.waitForFunction(() => S.tool === 'spot-elevation');
await anna.waitForSelector('#pv-side select[data-key="spot-new-level"]');
await clickModel(anna, ...slAt);
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].text.length === 1');
const slFirst = (await slListed(slPlan)).spots[0];
// A free click lands where the pointer is, to a part of a pixel (no rounding on the page, piece
// A157): a spot stands within a pixel of where Anna aimed.
const slPixel = await anna.evaluate(() => 1 / Math.abs(document.querySelector('#pv-canvas svg').getScreenCTM().a));
const slNear = (at, aim) => Math.abs(slSteps(at.x) / 6400 - aim[0]) <= slPixel && Math.abs(slSteps(at.y) / 6400 - aim[1]) <= slPixel;
check(
  slFirst.kind === 'elevation' && slFirst.host === 'F-sl' && slFirst.level === null && slNear(slFirst.at, slAt),
  `Anna's spot elevation stands on her floor at the point she clicked, read from the project datum, in the server's list (a pixel is ${slPixel.toFixed(1)} mm)`,
);
check(
  slSteps(slFirst.height) === 30000 * 6400 && slFirst.text.join() === '+30000 mm' && slFirst.exact,
  `the server reads the floor's top there, exactly: ${slFirst.text}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`);
  check((await slWords(page, slFirst.id)).join() === slFirst.text.join(), `the words beside the mark in ${name}'s plan are the server's`);
}
await shot(anna, 'anna-spot-elevation');

// Picked, it reads from the spot deck; it moves by its typed point; a point off the floor is refused.
await slLeave(anna);
await clickModel(anna, ...slAt);
await anna.waitForFunction((id) => S.sel === id, slFirst.id);
await anna.waitForSelector(`#pv-side [data-spot="${slFirst.id}"]`);
await anna.locator(`#pv-side select[data-key="spot-level:${slFirst.id}"]`).selectOption(slLevel.level);
await slHeld(ben, `(l) => l.spots[0].level === "${slLevel.level}"`);
const slFromDeck = (await slListed(slPlan)).spots[0];
check(
  slFromDeck.text.join() === '0 mm' && slSteps(slFromDeck.height) === 30000 * 6400,
  `read from the spot deck, the server shows ${slFromDeck.text}: the same floor top, from another zero`,
);
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`, slFromDeck.text.join()]);
}
pass('both plans write the new words beside the mark');
const slTo = [slAt[0] === 4000 ? 3000 : 4000, slAt[1]];
await anna.locator('#pv-side input[data-key="spot-at:x"]').fill(`${slTo[0]} mm`);
await anna.locator('#pv-side input[data-key="spot-at:x"]').press('Enter');
await slHeld(ben, `(l) => l.spots[0].at.x.endsWith(":${slTo[0] * 6400}")`);
check(slSteps((await slListed(slPlan)).spots[0].at.x) === slTo[0] * 6400, `Anna moves it by its typed point to x ${slTo[0]} mm, and Ben's page and the server have it there`);
await anna.locator('#pv-side input[data-key="spot-at:x"]').fill('9000 mm');
await anna.locator('#pv-side input[data-key="spot-at:x"]').press('Enter');
await anna.waitForSelector(`#pv-side [data-problem="spot:${slFirst.id}"]`);
check(
  (await anna.locator(`#pv-side [data-problem="spot:${slFirst.id}"]`).textContent()).includes('over no part of F-sl'),
  'a point off the floor is refused, in the server\'s words',
);
check(slSteps((await slListed(slPlan)).spots[0].at.x) === slTo[0] * 6400, 'and the spot stays where it was');
await anna.evaluate(() => select(null));

// A first listing worked out before an edit lands: Ben opens a second plan of the spot deck and comes
// back, and his page's first ask for the plan's spots is answered as the server has them then, but
// handed to his page only after Anna's move of the floor 300 mm up has reached it. An entry that comes
// before the first listing has the page ask again, so it shows the spot on the moved floor
// (+300 mm from the spot deck), not the answer from before. Her undo lowers the floor again.
await anna.evaluate(
  ([view, level]) => window.spare.edit('view.create', { view, kind: 'floor_plan', name: 'Spot deck plan two', level }),
  ['VP-sl2', slLevel.level],
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === 'VP-sl2'), 'a second plan of the spot deck is made');
await ben.click(slLeaf('Spot deck plan two'));
await ben.waitForFunction((view) => window.spare.openView === view && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), 'VP-sl2');
let slLetGo = () => {};
const slGate = new Promise((resolve) => {
  slLetGo = resolve;
});
let slAnswered = () => {};
const slFirstAnswer = new Promise((resolve) => {
  slAnswered = resolve;
});
let slAsked = false;
const slHoldFirst = async (route) => {
  if (slAsked) {
    await route.continue();
    return;
  }
  slAsked = true;
  const response = await route.fetch();
  slAnswered();
  await slGate;
  await route.fulfill({ response });
};
await ben.route(`**/views/${slPlan}/spots`, slHoldFirst);
try {
  await ben.click(slLeaf('Spot deck plan'));
  await slFirstAnswer;
  check(await ben.evaluate((view) => window.spare.openView === view && window.spare.spots.listing === null, slPlan), "Ben's page waits for its first listing of the plan, which the server has answered");
  const slLow = await anna.evaluate(() => window.spare.elements.get('F-sl').el.placement);
  await anna.evaluate((p) => window.spare.edit('element.move', { element: 'F-sl', placement: { x: p.x, y: p.y, z: p.z + 300 } }), slLow);
  await ben.waitForFunction((z) => window.spare.elements.get('F-sl')?.el.placement.z === z, slLow.z + 300);
  slLetGo();
  await slHeld(ben, '(l) => l.spots[0].text.join() === "+300 mm"');
  check((await slListed(slPlan)).spots[0].text.join() === '+300 mm', 'the server reads the spot on the floor moved 300 mm up: +300 mm');
  await ben.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="value"]`, '+300 mm']);
  pass("Ben's page asks again for an entry that came before its first listing, and writes the moved floor's +300 mm");
} finally {
  slLetGo();
  await ben.unroute(`**/views/${slPlan}/spots`, slHoldFirst);
}
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots[0].text.join() === "0 mm"');
pass("Anna's undo lowers the floor, and Ben's page shows 0 mm again");

// The floor deleted: no number, the server's words; Anna's undo brings the value back.
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots[0].text.length === 0');
const slGone = (await slListed(slPlan)).spots[0];
check(slGone.warnings[0]?.kind === 'spot.host_missing' && slGone.warnings[0].elements.join() === `${slFirst.id},F-sl`, 'with its floor deleted, the server lists the spot with a warning naming it and the floor, and no value');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slFirst.id}"] text[data-spot-words="warning"]`);
  check((await slWords(page, slFirst.id)).join() === `! ${slGone.warnings[0].words}`, `${name}'s plan writes the server's warning beside the mark, not a number`);
}
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots[0].text.join() === "0 mm"');
pass("Anna's undo puts the floor back, and both pages show the spot's value again");

// The Spot Coordinate tool: north and east from the model's origin, then from the survey point.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:spot-coordinate"]').click();
await anna.waitForFunction(() => S.tool === 'spot-coordinate');
await anna.waitForSelector('#pv-side [data-spot-survey-unset]');
for (const page of [anna, ben]) await page.waitForSelector('#pv-canvas g.element[data-id="F-sl"] .body');
const slAt2 = await slOnFloor(anna, 'F-sl');
check(slAt2 !== null, `a press at ${JSON.stringify(slAt2)} reaches the floor, which the undo put back`);
await clickModel(anna, ...slAt2);
await slHeld(ben, '(l) => l.spots.some((s) => s.kind === "coordinate" && s.text.length === 2)');
const slCoordinate = (await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate');
// North and east as the server writes them, to the model units' whole millimetre.
const slNorthEast = (text) => text.map((t) => Number(/^[NE] (-?[0-9.]+) mm$/.exec(t)?.[1]));
const slCoordAt = [slSteps(slCoordinate.at.x) / 6400, slSteps(slCoordinate.at.y) / 6400];
const [slNorth, slEast] = slNorthEast(slCoordinate.text);
check(
  slNear(slCoordinate.at, slAt2) && Math.abs(slNorth - slCoordAt[1]) <= 0.5 && Math.abs(slEast - slCoordAt[0]) <= 0.5 && !(await slListed(slPlan)).survey.set,
  `with no survey point set, the spot coordinate stands where Anna clicked and reads from the model's origin: ${slCoordinate.text}`,
);
await slHeld(anna, '(l) => l.spots.some((s) => s.kind === "coordinate" && s.text.length === 2)');
await anna.locator('#pv-side input[data-spot-survey="north"]').fill('1000000 mm');
await anna.locator('#pv-side input[data-spot-survey="east"]').fill('500000 mm');
await anna.click('#pv-side [data-act="stackspotsurvey"]');
await slHeld(ben, '(l) => l.survey.set');
await slHeld(ben, `(l) => l.spots.find((s) => s.kind === "coordinate").text.join() !== "${slCoordinate.text.join()}"`);
const slSurveyedText = (await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate').text;
const slSurveyed = slSurveyedText.join();
const [slSurveyNorth, slSurveyEast] = slNorthEast(slSurveyedText);
check(
  Math.abs(slSurveyNorth - (1000000 + slCoordAt[1])) <= 0.5 && Math.abs(slSurveyEast - (500000 + slCoordAt[0])) <= 0.5,
  `the survey point set, the server reads it from there: ${slSurveyed}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(([at, text]) => [...document.querySelectorAll(at)].map((t) => t.textContent).join() === text, [`#pv-canvas g.spot-mark[data-spot="${slCoordinate.id}"] text[data-spot-words="value"]`, slSurveyed]);
  pass(`${name}'s plan writes the new north and east beside the mark`);
}
await shot(ben, 'ben-spot-coordinate');
await slLeave(anna);

// The floor deleted again, now that a spot coordinate stands on it too: the coordinate keeps its
// north and east, which its point in plan still gives, and both pages write the server's warning
// under them beside its mark, as Anna's palette does when she picks it. Her undo puts the floor back.
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots.every((s) => s.warnings.length === 1)');
const slOrphan = (await slListed(slPlan)).spots.find((s) => s.kind === 'coordinate');
check(
  slOrphan.text.join() === slSurveyed && slOrphan.warnings[0].kind === 'spot.host_missing',
  `with its floor deleted, the server keeps the coordinate's north and east and gives the warning: ${slOrphan.warnings[0].words}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slOrphan.id}"] text[data-spot-words="warning"]`);
  check((await slWords(page, slOrphan.id)).join() === `${slSurveyed},! ${slOrphan.warnings[0].words}`, `${name}'s plan writes the coordinate's north and east and, under them, the server's warning`);
}
await anna.evaluate((id) => select(id), slOrphan.id);
await anna.waitForSelector(`#pv-side [data-spot="${slOrphan.id}"] [data-spot-warnings] [data-warning="spot.host_missing"]`);
const slPicked = anna.locator(`#pv-side [data-spot="${slOrphan.id}"]`);
check(
  (await slPicked.locator('[data-spot-text]').allTextContents()).join() === slSurveyed && (await slPicked.locator('[data-spot-warnings] li').allTextContents()).join() === slOrphan.warnings[0].words,
  "Anna's palette for the picked coordinate shows its north and east and the server's warning",
);
await anna.evaluate(() => select(null));
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.every((s) => s.warnings.length === 0)');
pass("Anna's undo puts the floor back, and both pages show the spots' values with no warning");

// A section across the floor, along the plan's x: both pages open it. Looking left of its line it
// looks along +y, so its drawing's x is the model's x.
await anna.evaluate(
  (view) => window.spare.edit('view.create', { view, kind: 'section', name: 'Spot section', from: { x: '1500 mm', y: '3500 mm' }, to: { x: '6500 mm', y: '3500 mm' }, look: 'left', depth: '1000 mm' }),
  slSection,
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === slSection), 'the section across the floor is made');
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot section'));
  await page.waitForFunction((view) => S.view === `sec-${view}` && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slSection);
}
const slEmpty = await slListed(slSection);
check(slEmpty.view_kind === 'section' && slEmpty.refusal === null && slEmpty.spots.length === 0, 'the section can hold spots, and holds none yet');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.click('#ribbon [data-act="stackspotarm"][data-a="elevation"]');
await anna.waitForSelector('#pv-side [data-spot-across-form]');
check((await anna.evaluate((view) => S.view === `sec-${view}`, slSection)), 'arming a spot leaves the section open');
await anna.locator('#pv-side select[data-key="spot-new-host"]').selectOption('F-sl');
await anna.locator('#pv-side input[data-key="spot-new-across"]').fill('4500 mm');
await anna.click('#pv-side [data-act="stackspotplace"]');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place');
const slCut = (await slListed(slSection)).spots[0];
check(
  slSteps(slCut.at.x) === 4500 * 6400 && slSteps(slCut.at.y) === 3500 * 6400 && slSteps(slCut.place.x) === 4500 * 6400 && slSteps(slCut.place.y) === 30000 * 6400 && slCut.text.join() === '+30000 mm',
  "the server stands Anna's spot on the floor's top where the section's line crosses it, 4500 mm across its drawing and 30 m up",
);
for (const page of [anna, ben]) await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"]`, { state: 'attached' });
pass('both pages draw it in the section');
// Both pages draw its mark with its tip where the server stands the spot: 4500 mm across and 30 m
// up the sheet (the drawing's y is written negated), read from the mark's own numbers. A floor is
// not in a section's drawing yet (server/src/section.rs names floors among what it does not draw),
// so the mark is held to the server's place rather than to a cut.
const slTipAt = (markAt) => document.querySelector(markAt)?.getAttribute('d')?.match(/^M(-?[\d.]+) (-?[\d.]+)/)?.slice(1).map(Number) ?? null;
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const tip = await (await page.waitForFunction(slTipAt, `#pv-canvas g.spot-mark[data-spot="${slCut.id}"] path`)).jsonValue();
  check(tip[0] === 4500 && tip[1] === -30000, `${name}'s page draws the mark with its tip where the server stands the spot, 4500 mm across and 30 m up (${JSON.stringify(tip)})`);
}
await shot(anna, 'anna-spot-in-section');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !window.spare.spots.armed);

// The floor deleted under the section's spot: it has no height there, so no place up the drawing, but
// the server still gives its place across (4500 mm), and both pages draw its mark there on the
// project's zero, with the server's warning beside it. A press on the mark picks it, its palette writes
// the warning and its place across, and Delete removes it. Two undos put the spot and then the floor
// back, and it stands on the floor again.
const slTipIs = ([markAt, x, y]) => {
  const tip = document.querySelector(markAt)?.getAttribute('d')?.match(/^M(-?[\d.]+) (-?[\d.]+)/)?.slice(1).map(Number);
  return Boolean(tip) && tip[0] === x && tip[1] === y;
};
await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-sl' }));
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place === null && l.spots[0].warnings.length === 1');
const slAdrift = (await slListed(slSection)).spots[0];
check(
  slAdrift.id === slCut.id && slAdrift.place === null && slSteps(slAdrift.across) === 4500 * 6400 && slAdrift.text.length === 0 && slAdrift.warnings[0].kind === 'spot.host_missing',
  `with its floor deleted, the server lists the section's spot with no place up the drawing, its place across (4500 mm) and the warning: ${slAdrift.warnings[0].words}`,
);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(slTipIs, [`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] path`, 4500, 0]);
  await page.waitForSelector(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] text[data-spot-words="warning"]`, { state: 'attached' });
  check((await slWords(page, slCut.id)).join() === `! ${slAdrift.warnings[0].words}`, `${name}'s page draws the spot 4500 mm across on the project's zero, with the server's warning`);
}
await anna.locator(`#pv-canvas g.spot-mark[data-spot="${slCut.id}"] circle[fill="transparent"]`).dispatchEvent('pointerdown', { button: 0 });
await anna.waitForFunction((id) => S.sel === id, slCut.id);
await anna.waitForSelector(`#pv-side [data-spot="${slCut.id}"] [data-spot-warnings] [data-warning="spot.host_missing"]`);
check(
  (await anna.locator(`#pv-side input[data-key="spot-across:${slCut.id}"]`).inputValue()).includes('4500'),
  "a press on the mark picks it: Anna's palette writes the warning and its place across, 4500 mm",
);
// The key goes to the page, not to a palette input the place across was typed in.
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Delete');
await slHeld(ben, '(l) => l.spots.length === 0');
check((await slListed(slSection)).spots.length === 0, 'Delete removes the spot with no floor under it, in the server and both pages');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].warnings.length === 1');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 1 && l.spots[0].place !== null && l.spots[0].text.join() === "+30000 mm"');
pass("Anna's two undos put the spot back and then its floor: it stands on the floor again, in both pages");

await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, '(l) => l.spots.length === 0');
check((await slListed(slSection)).spots.length === 0, "Anna's undo takes the section's spot away, in both pages and the server");

// Back in the plan: Delete removes the picked spot elevation; her undo puts it back.
for (const page of [anna, ben]) {
  await page.click(slLeaf('Spot deck plan'));
  await page.waitForFunction((view) => window.spare.openView === view && !S.view.startsWith('sec-') && window.spare.spots?.listing && window.spare.spots.wanted.endsWith(`/${view}`), slPlan);
}
const slNow = (await slListed(slPlan)).spots.find((s) => s.id === slFirst.id);
await clickModel(anna, slSteps(slNow.at.x) / 6400, slSteps(slNow.at.y) / 6400);
await anna.waitForFunction((id) => S.sel === id, slFirst.id);
await anna.keyboard.press('Delete');
await slHeld(ben, `(l) => !l.spots.some((s) => s.id === "${slFirst.id}")`);
check(!(await slListed(slPlan)).spots.some((s) => s.id === slFirst.id), 'Delete removes the spot elevation: the server and both pages have it no more');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await slHeld(ben, `(l) => l.spots.some((s) => s.id === "${slFirst.id}" && s.text.join() === "0 mm")`);
pass("Anna's undo puts the same spot back, reading as before");
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the spots, matches the server's`);
}
