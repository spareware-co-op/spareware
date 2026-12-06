console.log('\n   Levels at one height, and grid names that differ by case');
// Covers: app/tools/project/levels.js crates/construct-levels/ crates/construct-api/src/cloud/levels.rs
//   crates/construct-regen/src/levels.rs app/tools/architecture/grid.js crates/construct-grids/
//   crates/construct-api/src/cloud/grids.rs crates/construct-regen/src/datum.rs app/core/undo.js
//   crates/construct-api/src/cloud/undo.rs
// Levels may share an elevation, and only one of them there is a building storey: Ben makes a level
// at Level 1's height and the later one is not a storey; asking for a second building storey there
// is refused in the server's words. Grids are named exactly: Ea and EA are two grids, and the
// second EA is refused. Each step is undone and redone, and Anna reads the server.
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
await ben.locator('#ribbon [data-act="stacklevels"]').click();
await ben.waitForSelector(`${manager} [data-key="new-level-name"]`);
const atOne = (await asAnna('levels')).find((l) => l.id === '1');
await ben.locator(`${manager} [data-key="new-level-name"]`).fill('Datum at one');
await ben.locator(`${manager} [data-key="new-level-elevation"]`).fill(atOne.shown);
await ben.locator(`${manager} [data-key="new-level-make"]`).click();
const datumRow = () => asAnna('levels').then((all) => all.find((l) => l.name === 'Datum at one'));
const datum = await until(datumRow, (found) => found, 'the level at one height is listed');
check(datum.elevation === atOne.elevation, 'two levels stand at one height: the server lists both');
check(datum.storey === false && (await asAnna('levels')).find((l) => l.id === '1').storey === true, 'the later level is not a building storey and Level 1 still is');
check(
  (await ben.locator(`${manager} [data-key="level-storey:${datum.id}"]`).isChecked()) === false,
  "Ben's dialog shows the later level without its building storey box ticked",
);
await ben.locator(`${manager} [data-key="level-storey:${datum.id}"]`).check();
await ben.waitForSelector(`${manager} [data-problem="level:${datum.id}"]`);
const storeyWords = await ben.locator(`${manager} [data-problem="level:${datum.id}"]`).textContent();
check(
  /building storey at .* is already the building storey at that elevation/.test(storeyWords),
  `a second building storey at one height is refused in the server's words: ${storeyWords}`,
);
check((await datumRow()).storey === false, 'and the server still holds the level as no storey');
await closeDialog();
await undoRedo('A level at an existing height', datumRow, (found) => found === undefined, (found) => found?.storey === false);

const gridNames = () => anna.evaluate(() => [...(window.spare.datums.get(window.spare.model.id)?.values() ?? [])]
  .filter((piece) => piece.el.kind === 'grid').map((piece) => piece.el.name).sort());
await ben.evaluate(() => {
  window.spare.edit('grid.create', { grid: 'G-ea', name: 'Ea', x0: '20000', y0: '0', x1: '20000', y1: '5000' });
  window.spare.edit('grid.create', { grid: 'G-EA', name: 'EA', x0: '21000', y0: '0', x1: '21000', y1: '5000' });
});
await until(gridNames, (names) => names.includes('Ea') && names.includes('EA'), 'grids Ea and EA are both made');
pass('grids named Ea and EA are two grids, in both browsers');
await ben.evaluate(() => window.spare.edit('grid.create', { grid: 'G-EA2', name: 'EA', x0: '22000', y0: '0', x1: '22000', y1: '5000' }));
await ben.waitForFunction(() => /Another grid is already named/.test(document.getElementById('toast-m').textContent));
check((await gridNames()).filter((name) => name === 'EA').length === 1, 'a second grid named exactly EA is refused and changes nothing');
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'grid.create');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
await until(gridNames, (names) => !names.includes('EA') && names.includes('Ea'), 'the undo takes grid EA away');
await ben.locator('#qat [data-act="stackredo"]:not([aria-disabled="true"])').click();
await until(gridNames, (names) => names.includes('EA') && names.includes('Ea'), 'the redo puts grid EA back');
pass('undo and redo of grid EA leave Ea alone');

