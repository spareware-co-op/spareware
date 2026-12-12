console.log("\n   A floor type's layers and a floor's Constraints, on the page");
// Covers: app/tools/architecture/floor-type.js app/tools/architecture/slab-constraints.js
//   app/tools/architecture/floor.js app/tools/architecture/ceiling.js
//   crates/construct-slabs/src/layers.rs crates/construct-slabs/src/stored.rs
//   crates/construct-slabs/src/measure.rs crates/construct-regen/src/slabs.rs
//   crates/construct-api/src/cloud/floors.rs server/src/service.rs app/core/shapes.js
// As the other program's 2027, read on 12 Dec 2026 (construct-standard 04, Floor, E): a chosen
// floor's palette has Constraints (Level, Height Offset From Level, Related to Mass No) and its
// Dimensions read Elevation at Top, at Bottom, at Top Core and at Bottom Core. A Concrete 150 with
// 50 screed floor on Level 1 reads its top at the level, its core's top 50 below, its bottom 200
// below. Anna types an offset of 100 and every elevation rises 100, in Ben's page too; she moves
// it to the other level: it leaves Level 1's plan in both browsers, and the offset stays. Edit Type opens Type Properties ("System Family:
// Floor", Structure and Default Thickness 200.0); Edit... opens Edit Assembly: the other program's
// columns, no side words, the screed above the core boundary. Moving the top boundary up over the
// screed puts it in the core: OK, OK, and the floor's Elevation at Top Core is its top. A core
// with no layer is refused in the box. Her undo takes the type back; the floor is deleted at the end.
const ftFloor = 'F-type-props';
const ftType = 'floor-concrete-150-screed-50';
await anna.evaluate(
  ([floor, type]) =>
    window.spare.edit('floor.create', {
      element: floor,
      type,
      level: '1',
      boundary: { outer: [{ at: ['10600', '-2000'] }, { at: ['12000', '-2000'] }, { at: ['12000', '-1000'] }, { at: ['10600', '-1000'] }] },
    }),
  [ftFloor, ftType],
);
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${ftFloor}"]`, { state: 'attached' });
await anna.waitForFunction(() => window.spare.pending.length === 0);
await anna.keyboard.press('Escape');
const ftAt = await onPlan(anna, 11300, -1500);
await anna.mouse.click(ftAt.x, ftAt.y);
await anna.waitForFunction((id) => S.sel === id, ftFloor);
await anna.waitForSelector('#pv-side [data-slab-constraints]');
pass('Anna chooses the floor, and its palette has a Constraints group');

const ftLevel = '#pv-side select[aria-label="Level"]';
const ftOffset = '#pv-side input[aria-label="Height Offset From Level"]';
check(
  (await anna.locator(ftLevel).inputValue()) === '1' &&
    (await anna.locator(ftOffset).inputValue()) === '0 mm' &&
    (await anna.locator('#pv-side [data-key="slabcon-mass"]').textContent()) === 'No',
  'Constraints read Level 1, Height Offset From Level 0 mm and Related to Mass No',
);
// The four elevations as the server reads them, in millimetres, in the other program's order.
const ftElevations = async () => {
  const rows = (await asAnna(`parameters/${ftFloor}`)).parameters.filter((p) => p.id.startsWith('floor.elevation-'));
  return rows.map((p) => [p.name, Number.parseFloat(p.shown)]);
};
const ftBase = (await ftElevations())[0][1];
console.log(`      its top before: ${ftBase} mm`);
check(
  JSON.stringify(await ftElevations()) ===
    JSON.stringify([
      ['Elevation at Top', ftBase],
      ['Elevation at Bottom', ftBase - 200],
      ['Elevation at Top Core', ftBase - 50],
      ['Elevation at Bottom Core', ftBase - 200],
    ]),
  'its Dimensions read Elevation at Top, at Bottom (200 below), at Top Core (the screed\'s 50 below) and at Bottom Core',
);
await anna.waitForSelector('#pv-side [data-read-only="floor.elevation-top-core"]');
pass('the palette lists the four elevations among its read-only values');

// Height Offset From Level 100: one step, every elevation 100 higher, Ben's floor moved too.
await anna.locator(ftOffset).fill('100 mm');
await anna.locator(ftOffset).press('Tab');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'level.tie' && window.spare.pending.length === 0);
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@level.offset'] !== undefined, ftFloor);
check((await ftElevations())[0][1] === ftBase + 100, 'Height Offset From Level 100 raises Elevation at Top by 100');
check((await ftElevations())[2][1] === ftBase + 50, 'and the core with it');

// Another level: the offset stays 100, as read.
const ftOther = await anna.$$eval(`${ftLevel} option`, (options) => options.find((o) => !o.selected)?.value ?? null);
check(Boolean(ftOther), 'the Level list holds another level');
const ftOtherAt = Number.parseFloat((await asAnna('levels')).find((level) => level.id === ftOther).shown);
await anna.selectOption(ftLevel, ftOther);
for (const page of [anna, ben]) {
  await page.waitForFunction((id) => !window.spare.elements.has(id) && window.spare.pending.length === 0, ftFloor);
}
pass("moved to the other level, it leaves Level 1's plan in both browsers");
await until(ftElevations, (rows) => rows[0][1] === ftOtherAt + 100, 'its Height Offset From Level stays 100 mm: its top is 100 over the other level');
pass('its Height Offset From Level stays 100 mm: its top is 100 over the other level');
const ftUndo = async () => {
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  await anna.waitForFunction(() => window.spare.pending.length === 0);
};
await ftUndo();
await ftUndo();
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@level'] === '1', ftFloor);
check((await ftElevations())[0][1] === ftBase, 'her undo, twice, puts it back on Level 1 at 0');

// Edit Type: Type Properties, then Edit Assembly.
const ftTitle = (title) => anna.waitForFunction((want) => !document.querySelector('#dlg').hidden && document.querySelector('#dlg-h')?.textContent === want, title);
const ftCells = (selector) => anna.$$eval(selector, (cells) => cells.map((cell) => cell.textContent.trim()));
await anna.waitForSelector('#pv-side [data-act="stackedittype"]');
await anna.click('#pv-side [data-act="stackedittype"]');
await ftTitle('Type Properties');
check(
  (await ftCells('.wall-tp table.props td')).includes('System Family: Floor') &&
    JSON.stringify(await ftCells('.wall-tp-params tr th')) ===
      JSON.stringify(['Parameter', 'Value', 'Construction', 'Structure', 'Default Thickness', 'Materials and Finishes', 'Structural Material']) &&
    (await anna.locator('[data-key="floortp-thickness"]').textContent()) === '200.0',
  'Type Properties: System Family: Floor, Construction with Structure and Default Thickness 200.0, Materials and Finishes with Structural Material',
);
await anna.click('[data-act="stackfloortpstructure"]');
await ftTitle('Edit Assembly');
check(
  JSON.stringify(await ftCells('.wall-ea-layers tr:first-child th')) ===
    JSON.stringify(['', 'Function', 'Priority', 'Material', 'Thickness', 'Wraps', 'Structural Material', 'Variable']),
  "Edit Assembly's columns are the other program's",
);
check(
  (await anna.locator('[data-floor-assembly]').textContent()).includes('Floor') &&
    !(await anna.locator('[data-floor-assembly]').textContent()).includes('EXTERIOR SIDE') &&
    (await anna.locator('[data-key="floorea-total"]').textContent()) === '200.0 (Default)',
  'its Family is Floor, its Total thickness 200.0 (Default), with no side words',
);
const ftRows = () =>
  anna.$$eval('.wall-ea-layers tr', (rows) =>
    rows.slice(1).map((row) => row.querySelector('select[data-chg="flooreafunction"]')?.selectedOptions[0].textContent ?? row.cells[1].textContent));
check(
  JSON.stringify(await ftRows()) === JSON.stringify(['Finish 1', 'Core Boundary', 'Structure', 'Core Boundary']),
  'its rows run from the top: the screed, the core boundary, the concrete, the core boundary',
);
check(
  (await anna.locator('.wall-ea-layers tr:nth-child(4) input[aria-label="Structural Material"]').isChecked()) &&
    !(await anna.locator('.wall-ea-layers tr:nth-child(2) input[aria-label="Structural Material"]').isChecked()),
  'the core\'s concrete gives the structural material',
);

// A core with no layer is refused in the box.
await anna.click('.wall-ea-layers tr:nth-child(5) td.num');
await anna.click('[data-act="stackflooreaup"]');
check(
  JSON.stringify(await ftRows()) === JSON.stringify(['Finish 1', 'Core Boundary', 'Core Boundary', 'Structure']),
  'Up moves the lower boundary above the concrete',
);
await anna.click('[data-act="stackflooreaok"]');
await anna.waitForSelector('.wall-ea-error');
check(
  (await anna.locator('.wall-ea-error p').textContent()) === 'Error: the core needs a layer thicker than 0',
  'OK with no layer in the core is refused, and the box stays',
);
await anna.click('[data-act="stackflooreaclose"]');
await anna.click('[data-act="stackflooreadown"]');

// The top boundary up over the screed: the whole floor is its core.
await anna.click('.wall-ea-layers tr:nth-child(3) td.num');
await anna.click('[data-act="stackflooreaup"]');
check(
  JSON.stringify(await ftRows()) === JSON.stringify(['Core Boundary', 'Finish 1', 'Structure', 'Core Boundary']),
  'Up moves the top boundary over the screed, into the core',
);
await anna.click('[data-act="stackflooreaok"]');
await ftTitle('Type Properties');
check(!(await anna.locator('[data-act="stackfloortpapply"]').isDisabled()), 'back in Type Properties, Apply is on');
await anna.click('[data-act="stackfloortpok"]');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.type.layers' && window.spare.pending.length === 0);
const ftCore = async () => (await asAnna('floor-types')).types.find((t) => t.id === ftType).core;
check(JSON.stringify(await ftCore()) === JSON.stringify({ top: 0, bottom: 2 }), "the server's type has its core from the top: one step");
check((await ftElevations())[2][1] === ftBase, "the floor's Elevation at Top Core is now its top");
await ftUndo();
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo');
check(JSON.stringify(await ftCore()) === JSON.stringify({ top: 1, bottom: 2 }), 'her undo takes the type back');

// A layer's own flags (piece A300): Wraps on the screed above the core, a structural deck at 0
// inserted in the core giving the structural material.
const ftMaterials = (await asAnna('floor-types')).materials;
const ftMaterialName = (id) => ftMaterials.find((m) => m.id === id)?.name ?? id;
await anna.click('#pv-side [data-act="stackedittype"]');
await ftTitle('Type Properties');
check(
  (await anna.locator('[data-key="floortp-structural"]').textContent()) === ftMaterialName('concrete-regular'),
  "Type Properties' Structural Material is the concrete's: the core's structure layer gives it",
);
await anna.click('[data-act="stackfloortpstructure"]');
await ftTitle('Edit Assembly');
const ftTick = (row, label) => anna.locator(`.wall-ea-layers tr:nth-child(${row + 1}) input[aria-label="${label}"]`);
check(
  !(await ftTick(1, 'Wraps').isDisabled()) && (await ftTick(3, 'Wraps').isDisabled()) &&
    (await ftTick(1, 'Structural Material').isDisabled()) && !(await ftTick(3, 'Structural Material').isDisabled()),
  'Wraps can be ticked on the screed above the core and not on the concrete in it; Structural Material the other way round',
);
await ftTick(1, 'Wraps').check();
// The bottom boundary chosen: Insert puts a layer above it, in the core; it becomes a 0 mm deck.
await anna.click('.wall-ea-layers tr:nth-child(5) td.num');
await anna.click('[data-act="stackflooreainsert"]');
await anna.locator('.wall-ea-layers tr:nth-child(5) select[data-chg="flooreafunction"]').selectOption('structural_deck');
check(
  JSON.stringify(await ftRows()) === JSON.stringify(['Finish 1', 'Core Boundary', 'Structure', 'Structural Deck', 'Core Boundary']) &&
    (await anna.locator('.wall-ea-layers tr:nth-child(5) select[data-chg="flooreafunction"] option[value="structural_deck"]').count()) === 1,
  'a layer inserted above the bottom boundary is in the core, and its Function list offers Structural Deck',
);
await ftTick(4, 'Structural Material').check();
check(
  (await ftTick(4, 'Structural Material').isChecked()) && !(await ftTick(3, 'Structural Material').isChecked()),
  'ticking Structural Material on the deck clears it on the concrete: one layer at most gives it',
);
const ftDeckMaterial = await anna.locator('.wall-ea-layers tr:nth-child(5) select[data-chg="flooreamaterial"]').inputValue();
await anna.click('[data-act="stackflooreaok"]');
await ftTitle('Type Properties');
check(
  (await anna.locator('[data-key="floortp-structural"]').textContent()) === ftMaterialName(ftDeckMaterial),
  "the deck at 0 mm is taken, and Type Properties' Structural Material is now the deck's",
);
await anna.click('[data-act="stackfloortpok"]');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.type.layers' && window.spare.pending.length === 0);
const ftLayers = async () => (await asAnna('floor-types')).types.find((t) => t.id === ftType).layers;
const ftFlagged = await ftLayers();
check(
  ftFlagged.length === 3 &&
    ftFlagged[0].wraps === true &&
    ftFlagged[2].function === 'structural_deck' && ftFlagged[2].thickness === '0 mm' && ftFlagged[2].structural === true &&
    !ftFlagged[1].structural && !ftFlagged[1].wraps,
  `the server keeps the screed wrapping and the deck at 0 giving the structural material, in one step (${JSON.stringify(ftFlagged)})`,
);
await ftUndo();
await anna.waitForFunction(() => window.spare.steps.redo?.cmd === 'edit.undo');
const ftBack = await ftLayers();
check(ftBack.length === 2 && !ftBack[0].wraps && ftBack[1].structural === true, 'her undo takes the flags and the deck back');

await anna.evaluate((floor) => window.spare.edit('element.delete', { element: floor }), ftFloor);
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${ftFloor}"]`, { state: 'detached' });
pass('the floor is deleted, so the plan ends as it began');
