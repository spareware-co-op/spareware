console.log("\n   A wall type's regions split, assigned and merged");
// Covers: app/tools/architecture/wall-type.js app/tools/architecture/wall-type-regions.js
//   crates/construct-api/src/cloud/walls.rs crates/construct-walls/src/vertical.rs
//   crates/construct-walls/src/assembly.rs crates/construct-walls/src/stored.rs
// The other program's Modify Vertical Structure (read in its 2027, 12 Dec 2026, by its programming
// interface; construct-standard 02-walls, "Vertical structure"). Anna opens Edit Type and Edit
// Assembly on the layered wall's type, its preview in section: Split Region, Merge Regions and
// Assign Layers can be pressed, Sweeps and Reveals stay greyed. She types a Sample Height of 8000.
// Split Region, a press in the structure a quarter of the way up its section: it is two regions,
// split about 2000 up. Assign Layers, the exterior finish's row, a press in the lower piece: it is
// the finish's. OK and OK: the server's type keeps the Sample Height of 8000 and four regions, the
// finish's lower one kept from the base. Edit Assembly again, Merge Regions, a press in the
// structure's upper piece just above the split: OK and OK, the type is plain again, its Sample
// Height kept. Two undos leave the type as it was.
const rgTypeId = JSON.parse(await recordOn(anna, layeredId)).props['@type'];
const rgTypeOf = async () => (await asAnna('wall-types')).types.find((t) => t.id === rgTypeId);
const rgTypeAsItWas = JSON.stringify(await rgTypeOf());
const rgSvg = '#dlg-b .wall-ea-preview svg[data-preview="section"]';
const rgOpen = async () => {
  await anna.click('#pv-side [data-act="stackedittype"]');
  await wtTitle('Type Properties');
  await anna.click('[data-act="stackwalltpstructure"]');
  await wtTitle('Edit Assembly');
  if ((await anna.locator('[data-act="stackwalleapreview"]').textContent()) !== 'Preview >>') await anna.click('[data-act="stackwalleapreview"]');
  await anna.waitForSelector('#dlg-b .wall-ea-preview svg');
  await anna.selectOption('#dlg-b select[data-chg="walleaview"]', 'section');
  await anna.waitForSelector(rgSvg);
};
const rgOkOk = async () => {
  await anna.click('[data-act="stackwalleaok"]');
  await wtTitle('Type Properties');
  await anna.click('[data-act="stackwalltpok"]');
  await anna.waitForFunction(() => document.querySelector('#dlg').hidden);
};
// A press inside a rectangle of the section, at `fx` across it and `fy` down it.
const rgPress = async (rect, fx, fy) => {
  const r = await anna.$eval(rect, (one) => {
    const b = one.getBoundingClientRect();
    return [b.x, b.y, b.width, b.height];
  });
  await anna.mouse.click(r[0] + r[2] * fx, r[1] + r[3] * fy);
};
const rgTool = (key) => anna.locator(`[data-act="stackwalleatool"][data-a="${key}"]`);

// Back from the Workshop to the plan, where the wall is, in both browsers.
for (const page of [anna, ben]) {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector(`#pv-canvas g.element[data-id="${layeredId}"]`);
}
await anna.keyboard.press('Escape');
await pickWall(anna, layeredId);
await rgOpen();
check(
  !(await rgTool('split').isDisabled()) && !(await rgTool('merge').isDisabled()) && !(await rgTool('assign').isDisabled()) &&
    (await anna.locator('#dlg-b button', { hasText: 'Sweeps' }).isDisabled()) &&
    (await anna.locator('#dlg-b button', { hasText: 'Reveals' }).isDisabled()),
  'in section, Split Region, Merge Regions and Assign Layers can be pressed; Sweeps and Reveals stay greyed',
);
await anna.fill('#dlg-b input[data-chg="walleasample"]', '8000');
await anna.press('#dlg-b input[data-chg="walleasample"]', 'Tab');
// The box takes it and writes it back in its own spelling, to a tenth, as Total thickness reads.
await anna.waitForFunction(() => document.querySelector('#dlg-b input[data-chg="walleasample"]')?.value === '8000.0');
await rgTool('split').click();
await anna.waitForSelector('[data-act="stackwalleatool"][data-a="split"][aria-pressed="true"]');
// Before any region tool the section draws the layers, by row: the structure is row 3.
await rgPress(`${rgSvg} rect[data-layer="2"]`, 0.5, 0.75);
await anna.waitForSelector(`${rgSvg} rect[data-region="3"]`);
const rgSplitAt = Number(await anna.getAttribute(`${rgSvg} rect[data-region="1"]`, 'height'));
check(
  (await anna.locator(`${rgSvg} rect[data-region]`).count()) === 4 && Math.abs(rgSplitAt - 2000) < 60,
  `Split Region, a press in the structure a quarter of the way up: two regions, split ${rgSplitAt} up`,
);
await rgTool('assign').click();
await anna.waitForSelector('[data-act="stackwalleatool"][data-a="assign"][aria-pressed="true"]');
await anna.click('#dlg-b td.num[data-act="stackwallearow"][data-a="0"]');
await rgPress(`${rgSvg} rect[data-region="1"]`, 0.5, 0.5);
await anna.waitForSelector(`${rgSvg} rect[data-region="1"][data-layer="0"]`);
pass("Assign Layers, the exterior finish's row, a press in the lower piece: it is the finish's");
await rgOkOk();
await until(
  async () => (await rgTypeOf()).assembly.vertical,
  (vertical) =>
    Number.parseFloat(vertical?.sample) === 8000 &&
    vertical.regions?.length === 4 &&
    vertical.regions.some((region) => region.layer === 0 && Number.parseFloat(region.up[1].base) === rgSplitAt),
  "OK and OK: the server's type keeps a Sample Height of 8000 and four regions, the finish's lower one kept from the base",
);

await rgOpen();
await anna.waitForSelector(`${rgSvg} rect[data-region="3"]`);
await rgTool('merge').click();
await anna.waitForSelector('[data-act="stackwalleatool"][data-a="merge"][aria-pressed="true"]');
// The structure's upper piece, the only region of the structure now: pressed 2 pixels above its bottom.
const rgUpper = `${rgSvg} rect[data-layer="1"]`;
const rgUpperBox = await anna.$eval(rgUpper, (one) => {
  const b = one.getBoundingClientRect();
  return [b.x + b.width / 2, b.y + b.height - 2];
});
await anna.mouse.click(rgUpperBox[0], rgUpperBox[1]);
await anna.waitForFunction((svg) => document.querySelectorAll(`${svg} rect[data-region]`).length === 3, rgSvg);
pass("Merge Regions, a press in the structure's upper piece just above the split: three regions again");
await rgOkOk();
await until(
  async () => (await rgTypeOf()).assembly.vertical,
  (vertical) => Number.parseFloat(vertical?.sample) === 8000 && !vertical.regions,
  'OK and OK: the type is plain again, its Sample Height of 8000 kept',
);
for (let i = 0; i < 2; i += 1) await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(async () => JSON.stringify(await rgTypeOf()), (text) => text === rgTypeAsItWas, 'two undos leave the type as it was');
