console.log("\n   A wall's Constraints in its properties");
// Covers: app/tools/architecture/wall-constraints.js crates/construct-api/src/cloud/walls/reach.rs
//   crates/construct-api/src/cloud/walls.rs crates/construct-levels/ crates/construct-regen/src/levels.rs
//   app/core/plan.js app/core/undo.js
// Anna picks the Concrete 200 wall, Level 1 to Level 2. Its properties have the other program's
// Constraints rows (read in it, 2027, 12 Dec 2026): Base Constraint Level 1, Base Offset, Top
// Constraint "Up to level: Level 2", Unconnected Height greyed with the height it is built, and Top
// Offset. She types a Top Offset of 450: in both browsers its top is 450 above Level 2. A Base Offset
// of 250: its base rises and its top stays where it was. She makes its top Unconnected: the height it
// is built is kept as its own, Unconnected Height can be typed and Top Offset is greyed. An
// Unconnected Height of 0 is refused in the server's words under the rows, and nothing changes. Three
// undos leave the wall as it was, in both browsers. Ben touches none of it.
const conRows = (id) => `#pv-side [data-wall-constraints="${id}"]`;
const conField = (name) => anna.locator(`${conRows(layeredId)} [data-key="wallcon-${name}:${layeredId}"]`);
const typeIn = async (name, text) => {
  await conField(name).fill(text);
  await conField(name).press('Tab');
};
const propIs = (page, key, want) =>
  page.waitForFunction(([w, k, text]) => (window.spare.elements.get(w)?.el.props[k] ?? null) === text, [layeredId, key, want]);
const builtHeight = (page) =>
  page.evaluate((w) => {
    const b = window.spare.elements.get(w)?.shape?.bounds;
    return b ? b.max[2] - b.min[2] : null;
  }, layeredId);
const conWallAsItWas = await recordOn(anna, layeredId);
await anna.keyboard.press('Escape');
await pickWall(anna, layeredId);
await anna.waitForSelector(conRows(layeredId));
const heightBefore = await builtHeight(anna);
check(
  (await conField('base').inputValue()) === '1' &&
    (await conField('top').inputValue()) === '2' &&
    (await anna.locator(`${conRows(layeredId)} [data-key="wallcon-top:${layeredId}"] option:checked`).textContent()) === 'Up to level: Level 2' &&
    (await conField('height').isDisabled()) &&
    (await conField('height').inputValue()) === `${heightBefore} mm` &&
    !(await conField('topoffset').isDisabled()),
  "Anna picks the Concrete 200 wall: its Constraints read Level 1 to Up to level: Level 2, Unconnected Height greyed with the height it is built",
);
await typeIn('topoffset', '450');
for (const page of [anna, ben]) await propIs(page, '@top.offset', `length:q0:${450 * 6400}`);
await anna.waitForFunction(([w, h]) => {
  const b = window.spare.elements.get(w)?.shape?.bounds;
  return b && b.max[2] - b.min[2] === h;
}, [layeredId, heightBefore + 450]);
pass('a Top Offset of 450: in both browsers its top is 450 above Level 2, and it is built 450 higher');
await typeIn('offset', '250');
for (const page of [anna, ben]) await propIs(page, '@level.offset', `length:q0:${250 * 6400}`);
await anna.waitForFunction(([w, h]) => {
  const b = window.spare.elements.get(w)?.shape?.bounds;
  return b && b.max[2] - b.min[2] === h;
}, [layeredId, heightBefore + 200]);
check(
  JSON.parse(await recordOn(anna, layeredId)).props['@top.level'] === '2',
  'a Base Offset of 250: its base rises 250 and its top stays on Level 2, 450 above it',
);
await anna.locator(`${conRows(layeredId)} [data-key="wallcon-top:${layeredId}"]`).selectOption('unconnected');
for (const page of [anna, ben]) await propIs(page, '@top.level', null);
await anna.waitForFunction((w) => !document.querySelector(`#pv-side [data-key="wallcon-height:${w}"]`)?.disabled, layeredId);
check(
  (await builtHeight(anna)) === heightBefore + 200 &&
    (await conField('height').inputValue()) === `${heightBefore + 200} mm` &&
    (await conField('topoffset').isDisabled()),
  'she makes its top Unconnected: the height it is built is kept as its own, Unconnected Height can be typed and Top Offset is greyed',
);
const unconnected = await recordOn(anna, layeredId);
await typeIn('height', '0');
await anna.waitForSelector(`#pv-side [data-problem="wallcon:${layeredId}"]`);
check(
  (await anna.locator(`#pv-side [data-problem="wallcon:${layeredId}"]`).textContent()).endsWith('would be 0 mm high: a top is above its base.') &&
    (await recordOn(anna, layeredId)) === unconnected,
  "an Unconnected Height of 0 is refused in the server's words under the rows, and nothing changes",
);
await undoOnce(anna, 'wall.levels');
await undoOnce(anna, 'wall.levels');
await undoOnce(anna, 'wall.levels');
for (const page of [anna, ben]) await asBefore(page, layeredId, conWallAsItWas);
pass('three undos leave the wall as it was, in both browsers');
await anna.keyboard.press('Escape');
