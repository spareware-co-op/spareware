console.log('\n   Shapes built here and on the server');
// Covers: app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
await ben.waitForFunction(() => window.spare.checked > 0, null, { timeout: 15000 });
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

