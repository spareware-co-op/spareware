console.log('\n   Shapes built here and on the server');
// Covers: app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs
//   server/src/geometry.rs crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall of her own here, away from the others, and takes it back with her own undo at the
// end: Ben's page builds it and compares it with the server's, whatever state this run started on. A
// stretch that starts at the 3D view opens both pages on a saved state, and they have compared nothing
// yet (run 48727132011: Ben's page waited 15 s for a first compare that no edit was coming to make).
// Anna's, not Ben's: the undo two sections on is his last change's. Taken back with her undo, not
// deleted: an undo takes her last step off her undo order, so her order is as it was before this
// section, and 0100's "Anna's undo is her own" still finds the wall she deleted (run 48732807478: with a delete here her undo brought back this wall instead).
const shWall = 'W-shapes-here';
const shLevel = '1'; // Level 1, the seed's (0200 makes its plan; 0620 draws on Level 2 the same way)
const shBefore = await ben.evaluate(() => window.spare.checked);
await anna.evaluate(
  ([element, level]) => window.spare.edit('wall.draw', { element, type: 'wall-concrete-200', level, start: ['60000', '60000'], end: ['64000', '60000'], height: '2700 mm' }),
  [shWall, shLevel],
);
await ben.waitForFunction((id) => window.spare.elements.has(id), shWall, { timeout: 15000 });
await ben.waitForFunction((before) => window.spare.checked > before, shBefore, { timeout: 15000 }).catch(async (error) => {
  // What Ben's page holds of the wall, and the bodies it found different, if it compared none.
  const seen = await ben.evaluate((id) => {
    const piece = window.spare.elements.get(id);
    return {
      checked: window.spare.checked,
      mismatches: JSON.stringify(window.spare.mismatches ?? []).slice(0, 1500),
      piece: piece ? { built: Boolean(piece.shape), failed: piece.failed ?? null, stale: Boolean(piece.stale), ahead: Boolean(piece.ahead), seq: piece.seq } : null,
      waiting: window.spare.waitingCheckpoints?.length ?? null,
    };
  }, shWall);
  throw new Error(`${error.message}: Ben's page compared no body (${JSON.stringify(seen)})`);
});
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
// What there is to undo is read again after each edit (app/core/undo.js), so it is waited for.
await anna.waitForFunction(() => window.spare.steps?.undo?.cmd === 'wall.draw', null, { timeout: 15000 });
const shDrawn = await anna.evaluate(() => window.spare.steps.undo.seq);
pass("Anna's last step is the wall she drew here");
await anna.evaluate(() => window.spare.edit('edit.undo', {}));
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id) && window.spare.pending.length === 0, shWall, { timeout: 15000 });
// A redo names the undo it would reverse (crates/construct-api/src/cloud/undo.rs, `State`): hers,
// after the draw; her next undo is a step before the draw, or none.
await anna.waitForFunction(
  (drawn) => {
    const { undo, redo } = window.spare.steps ?? {};
    return redo?.cmd === 'edit.undo' && redo.seq > drawn && (!undo || undo.seq < drawn);
  },
  shDrawn,
  { timeout: 15000 },
);
pass("Anna's undo took her wall back, in both pages, and her next undo is her step before it");
