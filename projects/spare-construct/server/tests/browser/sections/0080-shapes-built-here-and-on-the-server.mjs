console.log('\n   Shapes built here and on the server');
// Covers: app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of her own here, away from the others, and deletes it at the end: Ben's page builds
// it and compares it with the server's, whatever state this run started on. A stretch that starts at
// the 3D view opens both pages on a saved state, and they have compared nothing yet (run 48727132011:
// Ben's page waited 15 s for a first compare that no edit was coming to make). Anna's, not Ben's:
// the undo two sections on is his last change's.
const shWall = 'W-shapes-here';
const shLevel = await anna.evaluate(() => [...window.spare.elements.values()].find((piece) => piece.el?.kind === 'wall')?.el.level);
check(Boolean(shLevel), `a level holds walls already (${shLevel})`);
const shBefore = await ben.evaluate(() => window.spare.checked);
await anna.evaluate(
  ([element, level]) => window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start: ['60000', '60000'], end: ['64000', '60000'], height: '2700 mm' }),
  [shWall, shLevel],
);
await ben.waitForFunction((id) => window.spare.elements.has(id), shWall, { timeout: 15000 });
await ben.waitForFunction((before) => window.spare.checked > before, shBefore, { timeout: 15000 });
const compared = await ben.evaluate(() => ({
  checked: window.spare.checked,
  mismatches: window.spare.mismatches,
}));
console.log(`      Ben's page compared ${compared.checked} bodies with the server's`);
if (compared.mismatches.length > 0) {
  console.log(`      bodies that differ: ${JSON.stringify(compared.mismatches).slice(0, 4000)}`);
}
check(compared.mismatches.length === 0, "every body built in the browser matches the server's");
const building = await ben.evaluate(() => ({
  viewing: window.spare.viewing,
  engine: window.spare.model.edition.engine,
}));
check(!building.viewing, `Ben's page builds the model's shapes itself, on the edition ${building.engine}`);
if (process.env.STACK_GEOMETRY === 'kernel') {
  check(building.engine === 'construct.kernel', "on the geometry kernel's edition, with the kernel's own package");
}
await anna.evaluate((element) => window.spare.edit('element.delete', { element }), shWall);
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id) && window.spare.pending.length === 0, shWall, { timeout: 15000 });
pass("Anna's wall deleted again, in both pages");
