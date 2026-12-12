console.log("\n   A wall type's layers, edited on the page");
// Covers: app/tools/architecture/wall-type.js app/core/plan.js app/core/registry.js
//   app/tools/modify/wall-end-marks.js crates/construct-walls/src/joining.rs
//   crates/construct-walls/src/joins/mod.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs
//   crates/construct-walls/ crates/construct-slabs/src/layers.rs crates/construct-api/src/cloud/walls.rs
// Anna chooses the Concrete 200 wall the section before drew and lined (225 mm: a 12.5 mm finish
// either side of 200 mm of concrete), opens Edit Type, and edits its layers in Edit Assembly as the
// other program's box has them (read from it, 2027, 11 Dec 2026): a layer inserted in the core and
// moved up out of it wraps; a layer of no thickness is refused in its words; a substrate outside a
// finish 1 is in order, a structure outside a substrate is not. OK and OK send the layers, core and
// wrapping as one step: the server's type and Ben's wall follow. Its type wrapping at its ends, a
// mark by each end of the chosen wall, on its interior side, offers to stop it wrapping there, as the
// other program's (read 12 Dec 2026): a click on the one at its end ends it square, in both
// browsers, and a click again wraps it; two undos leave it as it was. Anna's undo takes it all back.
const wtWallOf = () =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && p.el.props['@type'] === 'wall-concrete-200')
    ?.el.id;
const wtWall = await anna.evaluate(wtWallOf);
check(Boolean(wtWall), "the Concrete 200 wall the section before drew is on Anna's page");
const wtType = async () => (await asAnna('wall-types')).types.find((t) => t.id === 'wall-concrete-200');
check((await wtType()).thickness === '225 mm', 'its type is 225 mm thick, lined either side');
// The wall's first part, a little in from its start, away from the door the section before hosted.
const wtPart = await anna.locator(`g.element[data-id="${wtWall}"] polygon.part`).first().boundingBox();
await anna.keyboard.press('Escape');
await anna.mouse.click(wtPart.x + 6, wtPart.y + wtPart.height / 2);
await anna.waitForSelector('#pv-side [data-act="stackedittype"]');
pass('Anna chooses the wall, and its palette has Edit Type');

// The box shown with that title: a closed box keeps its last title, so it must be open too.
const wtTitle = (title) => anna.waitForFunction((want) => !document.querySelector('#dlg').hidden && document.querySelector('#dlg-h')?.textContent === want, title);
const wtCells = (selector) => anna.$$eval(selector, (cells) => cells.map((cell) => cell.textContent.trim()));
await anna.click('#pv-side [data-act="stackedittype"]');
await wtTitle('Type Properties');
check(
  JSON.stringify(await wtCells('.wall-tp-params tr th')) ===
    JSON.stringify(['Parameter', 'Value', 'Construction', 'Structure', 'Wrapping at Inserts', 'Wrapping at Ends', 'Width']),
  'Type Properties lists the Construction group: Structure, Wrapping at Inserts, Wrapping at Ends and Width',
);
check(
  (await wtCells('.wall-tp-params tr td')).includes('225.0') && (await anna.locator('[data-act="stackwalltpapply"]').isDisabled()),
  'its Width reads 225.0, and Apply is greyed until something changes',
);

await anna.click('[data-act="stackwalltpstructure"]');
await wtTitle('Edit Assembly');
check(
  JSON.stringify(await wtCells('.wall-ea-layers tr:first-child th')) ===
    JSON.stringify(['', 'Function', 'Priority', 'Material', 'Thickness', 'Wraps', 'Structural Material', 'Variable']),
  "Edit Assembly's columns are the other program's, Priority its own",
);
const wtFunctions = () =>
  anna.$$eval('.wall-ea-layers tr', (rows) =>
    rows.slice(1).map((row) => row.querySelector('select[data-chg="walleafunction"]')?.selectedOptions[0].textContent ?? row.cells[1].textContent));
check(
  JSON.stringify(await wtFunctions()) === JSON.stringify(['Finish 1', 'Core Boundary', 'Structure', 'Core Boundary', 'Finish 1']),
  'its rows run from the exterior: the finish, the core boundary, the concrete, the core boundary, the finish',
);
check(
  JSON.stringify(await wtCells('.wall-ea-layers tr:nth-child(2) select[data-chg="walleafunction"] option')) ===
    JSON.stringify(['Structure', 'Substrate', 'Thermal/Air Layer', 'Finish 1', 'Finish 2', 'Membrane Layer']),
  "a layer's function is one of the other program's six, in its order and words",
);
check(
  (await anna.locator('[data-key="wallea-total"]').textContent()) === '225.0 (Default)',
  'Total thickness reads 225.0 (Default)',
);
check(
  (await anna.locator('.wall-ea-layers tr:nth-child(4) input[data-key="wraps"]').isDisabled()) &&
    (await anna.locator('.wall-ea-layers tr:nth-child(2) input[data-key="structural"]').isDisabled()),
  'a core layer cannot wrap, and a shell layer cannot give the structural material',
);

// Insert above the concrete puts a structure layer of no thickness in the core; Up takes it out of
// the core, where it wraps.
await anna.click('.wall-ea-layers tr:nth-child(4) td.num');
await anna.click('[data-act="stackwalleainsert"]');
check(
  JSON.stringify(await wtFunctions()) === JSON.stringify(['Finish 1', 'Core Boundary', 'Structure', 'Structure', 'Core Boundary', 'Finish 1']) &&
    !(await anna.locator('.wall-ea-layers tr:nth-child(4) input[data-key="wraps"]').isChecked()),
  'Insert puts a structure layer above the chosen row, in the core, not wrapping',
);
await anna.click('[data-act="stackwalleaup"]');
check(
  JSON.stringify(await wtFunctions()) === JSON.stringify(['Finish 1', 'Structure', 'Core Boundary', 'Structure', 'Core Boundary', 'Finish 1']) &&
    (await anna.locator('.wall-ea-layers tr:nth-child(3) input[data-key="wraps"]').isChecked()),
  'Up moves it past the core boundary into the exterior shell, where its Wraps turns on by itself',
);
await anna.click('[data-act="stackwalleaok"]');
await anna.waitForSelector('.wall-ea-error');
check(
  (await anna.locator('.wall-ea-error p').textContent()) === "Error: Row   2: Zero Thickness Layer must have 'Membrane Layer' Function or be deleted",
  "OK with a layer of no thickness is refused in the other program's words, and the box stays",
);
await anna.click('[data-act="stackwalleaclose"]');

// The new layer made a 10 mm substrate keeps the priority it was inserted with, 1, as the other
// program's 2027 box keeps it. Priorities are the layers' own: going out from the core they must not
// fall, and each is 1 to 5.
const wtPriority = (row) => anna.locator(`.wall-ea-layers tr:nth-child(${row}) input[data-chg="walleapriority"]`);
await anna.locator('.wall-ea-layers tr:nth-child(3) input[data-chg="walleathickness"]').fill('10');
await anna.locator('.wall-ea-layers tr:nth-child(3) input[data-chg="walleathickness"]').press('Tab');
// Made a membrane, the 10 mm layer is refused on OK: a membrane is always 0 thick.
await anna.locator('.wall-ea-layers tr:nth-child(3) select[data-chg="walleafunction"]').selectOption('membrane');
await anna.click('[data-act="stackwalleaok"]');
await anna.waitForSelector('.wall-ea-error');
check(
  (await anna.locator('.wall-ea-error p').textContent()) === "Error: Row   2: 'Membrane Layer' Function requires zero Thickness",
  "OK with a membrane 10 mm thick is refused in the other program's words, and the box stays",
);
await anna.click('[data-act="stackwalleaclose"]');
await anna.locator('.wall-ea-layers tr:nth-child(3) select[data-chg="walleafunction"]').selectOption('structure');
await anna.locator('.wall-ea-layers tr:nth-child(3) select[data-chg="walleafunction"]').selectOption('substrate');
check(
  (await wtPriority(3).inputValue()) === '1' && (await wtPriority(2).inputValue()) === '4',
  'made a substrate, the new layer keeps priority 1; the finish outside it has 4',
);
await wtPriority(3).fill('5');
await wtPriority(3).press('Tab');
await anna.click('[data-act="stackwalleaok"]');
await anna.waitForSelector('.wall-ea-error');
check(
  (await anna.locator('.wall-ea-error p').textContent()).startsWith('Error: Row   1:'),
  "with the new layer at 5, the finish outside it at 4 is out of order, and the refusal names the finish's row",
);
await anna.click('[data-act="stackwalleaclose"]');
await wtPriority(3).fill('1');
await wtPriority(3).press('Tab');
await wtPriority(2).fill('6');
await wtPriority(2).press('Tab');
await anna.click('[data-act="stackwalleaok"]');
await anna.waitForSelector('.wall-ea-error');
check(
  (await anna.locator('.wall-ea-error p').textContent()) === 'Error: Row   1: the priority must be a whole number from 1 to 5',
  'a priority of 6 is refused',
);
await anna.click('[data-act="stackwalleaclose"]');
await wtPriority(2).fill('4');
await wtPriority(2).press('Tab');
await anna.locator('select[data-chg="walleaends"]').selectOption('exterior');
check(
  (await anna.locator('[data-key="wallea-total"]').textContent()) === '235.0 (Default)',
  'with the new layer 10 mm thick, Total thickness reads 235.0 (Default)',
);
await anna.click('[data-act="stackwalleaok"]');
await wtTitle('Type Properties');
check(
  (await wtCells('.wall-tp-params tr td')).includes('235.0') &&
    (await anna.locator('select[data-chg="walltpends"]').inputValue()) === 'exterior' &&
    !(await anna.locator('[data-act="stackwalltpapply"]').isDisabled()),
  "back in Type Properties the Width reads 235.0, Wrapping at Ends Exterior, and Apply is on; nothing is sent yet",
);
check((await wtType()).thickness === '225 mm', 'the server still has the type at 225 mm');
await anna.click('[data-act="stackwalltpok"]');
// A refusal of the box's edit is held for the box, which OK has closed: it is printed, so a red here
// says what the server said.
await until(wtType, (type) => type?.thickness === '235 mm', "OK sends it: the server's type is 235 mm").catch(async (error) => {
  console.log(`      the page holds: ${await anna.evaluate(() => JSON.stringify([...window.spare.problems.entries()]))}`);
  throw error;
});
const wtSent = await wtType();
check(
  wtSent.assembly.layers[1].function === 'substrate' &&
    wtSent.assembly.layers[1].priority === 1 &&
    wtSent.assembly.layers[0].priority === undefined &&
    wtSent.assembly.layers[1].wraps === true &&
    wtSent.assembly.core.exterior === 2 &&
    wtSent.assembly.wrap?.ends === 'exterior',
  "its second layer is the 10 mm substrate at its own priority 1 (the finish keeps its function's), wrapping, outside the core, and it wraps at its ends on the exterior",
);
// Each layer is drawn as the engine builds it: the stand-in a part a layer; the kernel a layer that
// turns round the wall's free ends as its strip and a turn at each end (its suite's
// a_wall_wraps_at_its_free_ends_and_its_inserts), so the finish and the substrate on the exterior
// are three parts each and the concrete and the inner finish one: eight.
const wtDrawn = (page) =>
  page.evaluate((id) => [...document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`)].map((p) => p.dataset.function), wtWall);
const wtWant = process.env.STACK_GEOMETRY === 'kernel'
  ? { finish: 4, substrate: 3, structure: 1 }
  : { finish: 2, substrate: 1, structure: 1 };
await ben
  .waitForFunction(
    ([id, want]) => {
      const drawn = [...document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`)].map((p) => p.dataset.function);
      const tally = {};
      for (const f of drawn) tally[f] = (tally[f] ?? 0) + 1;
      return JSON.stringify(Object.entries(tally).sort()) === JSON.stringify(Object.entries(want).sort());
    },
    [wtWall, wtWant],
  )
  .catch(async (error) => {
    console.log(`      Ben's page draws the parts: ${JSON.stringify(await wtDrawn(ben))}`);
    throw error;
  });
pass("Ben's page draws the wall again in its four layers, each as the engine builds it, and nothing else");

// The wrapping at each end of the chosen wall, by the marks by its ends.
const wtGrips = `#pv-canvas g.wall-grips[data-grips="${wtWall}"]`;
const wtMarks = `#pv-canvas g.wall-marks[data-grips="${wtWall}"]`;
const wtOffAt = (page, want) =>
  page.waitForFunction(
    ([w, text]) => {
      const piece = window.spare.elements.get(w);
      const own = JSON.stringify(piece?.el.recipe.args.wrapping?.off ?? []);
      return own === text && JSON.stringify(piece?.fill?.recipe?.args?.wrap?.off ?? []) === text;
    },
    [wtWall, JSON.stringify(want)],
  );
const wtCentre = async (locator, what) => {
  const box = await boxOf(locator, what);
  return [box.x + box.width / 2, box.y + box.height / 2];
};
const wtWrapUndo = async () => {
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'wall.wrap');
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
};
const wtWrapBefore = await anna.evaluate((w) => JSON.stringify(window.spare.elements.get(w)?.el ?? null), wtWall);
await anna.waitForSelector(`${wtMarks} [data-wall-wrap-end="end"]`);
const wtMarksNow = () =>
  anna
    .locator(`${wtMarks} [data-wall-wrap-end]`)
    .evaluateAll((marks) => marks.map((m) => `${m.dataset.wallWrapEnd} ${m.dataset.wraps} ${m.getAttribute('aria-label')}`));
check(
  JSON.stringify(await wtMarksNow()) === JSON.stringify(['start true Stop wrapping at its start', 'end true Stop wrapping at its end']),
  'its type wrapping at its ends, a mark by each end of the chosen wall offers to stop it wrapping there',
);
const wtStart = await wtCentre(anna.locator(`${wtGrips} [data-wall-end="0"]`), 'its start dot');
const wtEnd = await wtCentre(anna.locator(`${wtGrips} [data-wall-end="1"]`), 'its end dot');
const wtFlip = await wtCentre(anna.locator(`${wtGrips} [data-wall-flip]`), 'its flip arrows');
const wtMark = await wtCentre(anna.locator(`${wtMarks} [data-wall-wrap-end="end"]`), 'the mark by its end');
const wtSide = (p) => Math.sign((wtEnd[0] - wtStart[0]) * (p[1] - wtStart[1]) - (wtEnd[1] - wtStart[1]) * (p[0] - wtStart[0]));
const wtFrom = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
check(
  wtSide(wtFlip) !== 0 && wtSide(wtMark) === -wtSide(wtFlip) && wtFrom(wtMark, wtEnd) < wtFrom(wtMark, wtStart),
  "the one by its end sits by that end on the wall's interior side, across it from the flip arrows",
);
await anna.mouse.click(...wtMark);
for (const page of [anna, ben]) await wtOffAt(page, ['end']);
await anna.waitForSelector(`${wtMarks} [data-wall-wrap-end="end"][data-wraps="false"]`);
check(
  JSON.stringify(await wtMarksNow()) === JSON.stringify(['start true Stop wrapping at its start', 'end false Wrap at its end']),
  "she clicks it: the wall stops wrapping at its end, filled so by the server in both browsers, and that mark now offers to wrap it again",
);
await anna.mouse.click(...wtMark);
for (const page of [anna, ben]) await wtOffAt(page, []);
check(
  (await anna.evaluate((w) => window.spare.elements.get(w)?.el.recipe.args.wrapping, wtWall)) === undefined,
  'a click again wraps it there: the wall keeps no wrapping of its own',
);
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 4000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, wrapped at one end and at both, matches the server's`);
}
await wtWrapUndo();
for (const page of [anna, ben]) await wtOffAt(page, ['end']);
await wtWrapUndo();
for (const page of [anna, ben]) {
  await page.waitForFunction(([w, text]) => JSON.stringify(window.spare.elements.get(w)?.el ?? null) === text, [wtWall, wtWrapBefore]);
}
pass('two undos leave the wall as it was, in both browsers');

// Cancel keeps nothing: a deleted layer in Edit Assembly, then Cancel in Type Properties.
await anna.click('#pv-side [data-act="stackedittype"]');
await wtTitle('Type Properties');
await anna.click('[data-act="stackwalltpstructure"]');
await wtTitle('Edit Assembly');
await anna.click('.wall-ea-layers tr:nth-child(3) td.num');
await anna.click('[data-act="stackwalleadelete"]');
await anna.click('[data-act="stackwalleaok"]');
await wtTitle('Type Properties');
check((await wtCells('.wall-tp-params tr td')).includes('225.0'), 'deleting the substrate shows a Width of 225.0');
await anna.click('[data-act="stackwalltpcancel"]');
await anna.waitForFunction(() => document.querySelector('#dlg').hidden);
await anna.click('#pv-side [data-act="stackedittype"]');
await wtTitle('Type Properties');
check((await wtCells('.wall-tp-params tr td')).includes('235.0'), 'Cancel kept nothing: the type opens again at 235.0');
await anna.click('[data-act="stackwalltpcancel"]');

// One undo takes the whole edit back.
await anna.keyboard.press('Escape');
await anna.keyboard.press('Control+z');
await until(wtType, (type) => type?.thickness === '225 mm' && !type.assembly.wrap, "Anna's one undo takes the layers and the wrapping back");
await ben.waitForFunction(
  ([id, count]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length === count,
  [wtWall, 3],
);
pass("and Ben's page draws the wall in its three layers again");
