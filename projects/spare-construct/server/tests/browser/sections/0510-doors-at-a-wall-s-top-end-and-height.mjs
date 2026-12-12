console.log("\n   Doors at a wall's top, end and height");
// Covers: app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs app/tools/architecture/wall.js crates/construct-walls/
//   crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs crates/construct-params/
//   crates/construct-api/src/cloud/params.rs crates/construct-regen/src/parameters.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall strip 200 mm high in clear ground and puts a 900 by 2100 door through it with
// the family tool: nothing of the strip is left over the door, and the server takes it. She puts
// another over the strip's end; the wall is cut to its end. Each she sets exactly along the wall
// in its properties, and the wall's area, as the server reads it, is what the doors leave: 3000 by
// 200 = 0.60 m², less 900 x 200 = 0.42 m², less the 650 mm of the second inside the strip, 0.29
// m². Her undos take the second door away and her redos put it back. She draws a wall
// 3000 mm high below it; Ben places a door on it at a height of 1000 mm above its base, typed in
// the family tool, so its head passes the wall's top: 9.00 m² less 900 x 2000 = 7.20 m². He lowers
// it to 500 mm in its properties (7.11 m²), and his undo raises it again. On the kernel's run the
// server cuts each wall and names only the faces each door makes inside it; the stand-in cuts
// nothing, and both builders take the same doors. Each body the pages build is the server's.
await anna.keyboard.press('Escape');
await ben.keyboard.press('Escape');
// Both on the floor plan of Level 1 (the section before left them on Level 2's), in Architecture.
for (const page of [anna, ben]) {
  await page.click('#browser [data-act="view"][data-a="l1"]');
  await page.waitForSelector('#pv-canvas g.element[data-id="D-101"]');
}
await cwHome(anna);
await cwHome(ben);
// A change of level makes a page drop its pieces and load the level's again, one by one, each once
// it is built (slower on the kernel's run): what it holds and draws is read only once that has
// settled, the same set of pieces for three reads half a second apart.
const oeSettled = async (page, name) => {
  let last = '';
  let same = 0;
  for (let tries = 0; tries < 120 && same < 3; tries += 1) {
    const now = await page.evaluate(() => JSON.stringify([...window.spare.elements.keys()].sort()));
    same = now === last ? same + 1 : 0;
    last = now;
    await page.waitForTimeout(500);
  }
  check(same >= 3, `${name}'s page has loaded Level 1's pieces`);
  return JSON.parse(last);
};
const oeKnown = [...new Set([...(await oeSettled(anna, 'Anna')), ...(await oeSettled(ben, 'Ben'))])];
// Clear ground on Anna's plan: the first place on a 250 mm grid, inside the plan's view, where
// nothing that stands on the level (a wall, a door, a window, a column, a stair, a railing) comes
// within 500 mm of a rectangle 3000 by 1500 mm. A floor, a room or an area under it is no bar.
const oeSeek = await anna.evaluate(() => {
  const svg = document.querySelector('#pv-canvas svg');
  const r = svg.getBoundingClientRect();
  const back = svg.getScreenCTM().inverse();
  const toModel = (x, y) => {
    const p = svg.createSVGPoint();
    p.x = x;
    p.y = y;
    const m = p.matrixTransform(back);
    return [m.x, m.y];
  };
  const [ax, ay] = toModel(r.left + 60, r.top + 60);
  const [bx, by] = toModel(r.right - 60, r.bottom - 60);
  const [x0, x1, y0, y1] = [Math.min(ax, bx), Math.max(ax, bx), Math.min(ay, by), Math.max(ay, by)];
  // What this plan draws: an element of another level is not in its way.
  const drawn = new Set([...document.querySelectorAll('#pv-canvas g.element[data-id]')].map((g) => g.getAttribute('data-id')));
  const standing = /^(wall\.|door\.|family\.|column|stair|railing|opening\.wall|block)/;
  // Each one's box as the plan draws it (on the kernel's run a shape may still be on its way).
  const boxes = [];
  for (const g of document.querySelectorAll('#pv-canvas g.element[data-id]')) {
    const piece = window.spare.elements.get(g.getAttribute('data-id'));
    if (!standing.test(piece?.el?.recipe?.op ?? '')) continue;
    const s = g.getBoundingClientRect();
    if (s.width === 0 && s.height === 0) continue;
    const [px, py] = toModel(s.left, s.top);
    const [qx, qy] = toModel(s.right, s.bottom);
    boxes.push([Math.min(px, qx), Math.min(py, qy), Math.max(px, qx), Math.max(py, qy)]);
  }
  const clear = (sx, sy) =>
    boxes.every(([bx0, by0, bx1, by1]) => bx1 < sx - 500 || bx0 > sx + 3500 || by1 < sy - 500 || by0 > sy + 2000);
  for (let sy = Math.ceil(y0 / 250) * 250; sy + 1500 <= y1; sy += 250) {
    for (let sx = Math.ceil(x0 / 250) * 250; sx + 3000 <= x1; sx += 250) {
      if (clear(sx, sy)) return { at: [sx, sy] };
    }
  }
  return { at: null, view: [x0, x1, y0, y1].map(Math.round), standing: boxes.length, drawn: drawn.size };
});
check(oeSeek.at !== null, `there is clear ground on Anna's plan for two walls: ${JSON.stringify(oeSeek)}`);
const [oeX, oeY] = oeSeek.at;
const oeArea = async (wall) => (await asAnna(`parameters/${wall}`)).parameters.find((p) => p.id === 'wall.area')?.shown;
// The walls a page holds that are not among `known`, each with its line as the server filled it.
const oeNewWalls = (page, known) =>
  page.evaluate((k) => {
    const steps = (text) => Number(String(text).split(':').pop()) / 6400;
    return [...window.spare.elements.values()]
      .filter((p) => p.el.recipe.op === 'wall.layered' && !k.includes(p.el.id))
      .map((p) => {
        const args = p.fill?.recipe?.args;
        const { x, y } = p.el.placement;
        const line = args?.start ? [...args.start.map(steps), ...args.end.map(steps)] : null;
        return { id: p.el.id, line: line && [line[0] + x, line[1] + y, line[2] + x, line[3] + y] };
      });
  }, known);
// The wall a page holds along `want`, once the server has filled it there: found by its line, so
// a wall another section left in a page (of another level) is never taken for it.
const oeWallAlong = async (page, name, known, want) => {
  for (let tries = 0; tries < 300; tries += 1) {
    const found = (await oeNewWalls(page, known)).find((w) => w.line && mdSame(w.line, want));
    if (found) return found.id;
    await page.waitForTimeout(100);
  }
  throw new Error(`FAILED: ${name}'s page holds a wall along ${want.join(', ')}; its new walls: ${JSON.stringify(await oeNewWalls(page, known))}`);
};
const oeDraw = async (y, height, known) => {
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForSelector(wallTopField);
  // No first point is held from before: the wall runs from Anna's first click.
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend);
  await anna.locator(wallTopField).selectOption({ value: '' });
  await anna.waitForSelector('#pv-side input[data-key="wall-height"]');
  await anna.locator('#pv-side input[data-key="wall-height"]').fill(height);
  await anna.locator('#pv-side input[data-key="wall-height"]').press('Enter');
  // Each end clicked with the plan zoomed in about it (a pixel 3 mm or less): on the plan fitted to
  // the whole level a pixel is many millimetres, and the snaps' reach of a few pixels took the end
  // to something drawn some 50 mm off.
  // The wall runs between the points the wall tool took (a point of something drawn within the snaps'
  // reach can hold a click a few millimetres off the one aimed at): the first as the tool holds it
  // after the click (bare paper shows no snap mark), the second as its snap mark shows it, on one
  // level line 3000 mm long, within the snaps' reach of the point aimed at (ten pixels of 3 mm or
  // less, as it is clicked zoomed in: an apparent intersection 25 mm off has held it).
  const marks = [await cwClickZoomed([oeX, y])];
  const held = await anna.evaluate(() => S.pend);
  marks.push(await cwClickZoomed([oeX + 3000, y]));
  await anna.keyboard.press('Escape');
  marks.push(`first point held at ${held?.join(' ')}`);
  const ats = [held, marks[1].match(/ at (-?[\d.]+) (-?[\d.]+)$/)?.slice(1).map(Number) ?? null];
  check(
    ats.every(Boolean) &&
      Math.abs(ats[0][1] - ats[1][1]) < 0.01 &&
      Math.abs(ats[1][0] - ats[0][0] - 3000) < 0.01 &&
      Math.abs(ats[0][0] - oeX) <= 30 &&
      Math.abs(ats[0][1] - y) <= 30,
    `the wall ${height} high is drawn on one level line 3000 mm long, where Anna aimed (${JSON.stringify(marks)})`,
  );
  const want = [...ats[0], ...ats[1]];
  const wall = await oeWallAlong(anna, 'Anna', known, want);
  check((await oeWallAlong(ben, 'Ben', known, want)) === wall, `the wall Anna drew ${height} high is in Ben's page`);
  return wall;
};
const oeFamilyOn = (page, wall, known) =>
  page.evaluate(([w, k]) => [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === w && !k.includes(p.el.id))?.el.id ?? null, [wall, known]);
// The family tool with the library's single swing door, 900 by 2100, at `up` above the wall's base.
const oeDoorTool = async (page, up) => {
  await page.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:family"]');
  await page.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
  await page.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Single swing door' });
  await page.waitForSelector('#pv-side select[data-key="family-type"] option', { state: 'attached' });
  await page.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '900 x 2100' });
  await page.locator('#pv-side input[data-key="family-tool-up"]').fill(up);
  await page.locator('#pv-side input[data-key="family-tool-up"]').press('Enter');
};
// A door placed with the family tool by a click `along` the wall at `y`, then set exactly along it
// in its properties; it is let go of after.
const oePlace = async (page, other, wall, y, along) => {
  const known = await page.evaluate(() => [...window.spare.elements.keys()]);
  await mdClick(page, oeX + along, y + 30);
  const door = await mdUntil(() => oeFamilyOn(other, wall, known), (id) => id !== null, `the door placed on ${wall} is in both pages`);
  await page.keyboard.press('Escape');
  await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const at = await box(page, door);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await page.waitForSelector(`#pv-side [data-family-properties="${door}"] input[data-key="family-along"]`);
  await page.locator('#pv-side input[data-key="family-along"]').fill(`${along} mm`);
  await page.locator('#pv-side input[data-key="family-along"]').press('Enter');
  const alongIs = (id) => window.spare.elements.get(id)?.el.props['@host.along'];
  await mdUntil(() => other.evaluate(alongIs, door), (stored) => stored === `length:q0:${along * 6400}`, `the door is ${along} mm along its wall in both pages`);
  return door;
};
// On the kernel's run, the faces door `door` makes in `wall`, as the server names them.
const oeFaces = async (wall, door) =>
  ((await asAnna(`shape/${wall}`)).built?.result?.shape?.names ?? []).filter((n) => n.role.startsWith(`tool(${door}).`)).map((n) => n.role.slice(`tool(${door}).`.length)).sort();
const oeKernel = process.env.STACK_GEOMETRY === 'kernel';

// The strip, 200 mm high, and a door through it.
const oeStrip = await oeDraw(oeY, '200 mm', oeKnown);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.60 m²', 'the strip is 3000 by 200 mm, 0.60 m²');
await oeDoorTool(anna, '0 mm');
const oeThrough = await oePlace(anna, ben, oeStrip, oeY, 1500);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.42 m²', 'the door through the strip takes 900 by 200 mm of it, to 0.42 m²');
if (oeKernel) {
  await mdUntil(() => oeFaces(oeStrip, oeThrough), (faces) => JSON.stringify(faces) === '["jamb.end","jamb.start"]', 'the server cuts the strip through, the door making only its jambs');
}
pass("Anna's door through the 200 mm wall strip is taken: nothing of the strip is over it, and its area is 0.42 m²");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.waitForFunction((id) => !window.spare.claims.has(id), oeThrough);

// A second door over the strip's end: 650 mm of it inside.
await oeDoorTool(anna, '0 mm');
const oeAtEnd = await oePlace(anna, ben, oeStrip, oeY, 2800);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.29 m²', 'the door over the end takes 650 by 200 mm more, to 0.29 m²');
if (oeKernel) {
  await mdUntil(() => oeFaces(oeStrip, oeAtEnd), (faces) => JSON.stringify(faces) === '["jamb.start"]', 'the door over the end makes no jamb past it, and no head');
}
pass("Anna's door over the strip's end is taken: the wall is cut to its end, 0.29 m² left");
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// Her undos take the second door away: its move along the wall (when her click had not put it
// exactly there already, so there was one) and its placing; as many redos put it back.
const oeStep = (page, way) => page.evaluate((w) => (window.spare.pending.length === 0 ? window.spare.steps[w]?.cmd ?? null : 'pending'), way);
const oeUndone = [];
while (await anna.evaluate((id) => window.spare.elements.has(id), oeAtEnd)) {
  const cmd = await mdUntil(() => oeStep(anna, 'undo'), (c) => c === 'family.move' || c === 'family.place', "Anna's last step is the second door's");
  check(oeUndone.length < 2 && !oeUndone.includes(cmd), `one undo for each of the door's steps: ${[...oeUndone, cmd].join(', ')}`);
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  oeUndone.push(cmd);
  // Her page drops the door, and reads her steps again, only when the undo's entry reaches it; the
  // server's acknowledgement may come first and empty her pending edits, and Ben's page may have
  // the entry before hers. Without the wait on her own page the loop read her old steps (#1546).
  if (cmd === 'family.place') {
    await ben.waitForFunction((id) => !window.spare.elements.has(id), oeAtEnd);
    await anna.waitForFunction((id) => !window.spare.elements.has(id), oeAtEnd);
  } else await mdUntil(() => oeStep(anna, 'undo'), (c) => c === 'family.place', 'the move is undone');
}
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.42 m²', 'without the second door the strip is 0.42 m² again');
pass(`Anna's undos (${oeUndone.join(', ')}) take the door over the end away, in Ben's page too`);
// A redo is the server's: it redoes her last undo (the step it lists is that undo, `edit.undo`).
for (const cmd of [...oeUndone].reverse()) {
  await mdUntil(() => oeStep(anna, 'redo'), (c) => c === 'edit.undo', `Anna has an undo to redo, the door's ${cmd}`);
  await anna.click('#qat [data-act="stackredo"]:not([aria-disabled="true"])');
  if (cmd === 'family.place') await anna.waitForFunction((id) => window.spare.elements.has(id), oeAtEnd);
  else await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.along'] === `length:q0:${2800 * 6400}`, oeAtEnd);
}
await ben.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.along'] === `length:q0:${2800 * 6400}`, oeAtEnd);
await mdUntil(() => oeArea(oeStrip), (shown) => shown === '0.29 m²', 'the redos put it back, 0.29 m²');
pass('and her redos put it back where she set it');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });

// A wall 3000 mm high, and Ben's raised door on it: placing a door writes the door alone, so Ben
// may place it on the wall Anna has just drawn; he touches nothing else of hers.
const oeTall = await oeDraw(oeY + 1500, '3000 mm', await anna.evaluate(() => [...window.spare.elements.keys()]));
await mdUntil(() => oeArea(oeTall), (shown) => shown === '9.00 m²', 'the tall wall is 3000 by 3000 mm, 9.00 m²');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await cwHome(ben);
await oeDoorTool(ben, '1000 mm');
const oeRaised = await oePlace(ben, anna, oeTall, oeY + 1500, 1500);
check(
  (await anna.evaluate((id) => window.spare.elements.get(id).el.props['@host.up'], oeRaised)) === `length:q0:${1000 * 6400}`,
  "Ben's door stands 1000 mm above its wall's base, as he typed it in the family tool",
);
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.20 m²', "the raised door's head passes the top: 900 by 2000 mm of it inside, 7.20 m² left");
if (oeKernel) {
  await mdUntil(() => oeFaces(oeTall, oeRaised), (faces) => JSON.stringify(faces) === '["jamb.end","jamb.start","sill"]', 'the raised door makes its jambs and its sill, no head');
}
pass("Ben's raised door is taken at its height, its head through the wall's top");
await ben.waitForSelector(`#pv-side [data-family-properties="${oeRaised}"] input[data-key="family-up"]`);
await ben.locator('#pv-side input[data-key="family-up"]').fill('500 mm');
await ben.locator('#pv-side input[data-key="family-up"]').press('Enter');
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.11 m²', 'lowered to 500 mm the door is all inside, 7.11 m² left');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.up'] === `length:q0:${500 * 6400}`, oeRaised);
pass("Ben lowers the door to 500 mm in its properties; Anna's page has it there");
await ben.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'family.move');
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction((id) => window.spare.elements.get(id)?.el.props['@host.up'] === `length:q0:${1000 * 6400}`, oeRaised);
await mdUntil(() => oeArea(oeTall), (shown) => shown === '7.20 m²', "Ben's undo raises it to 1000 mm again");
pass("Ben's undo raises the door to 1000 mm again, in Anna's page too");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await mdBodiesMatch([oeStrip, oeTall, oeThrough, oeAtEnd, oeRaised], 'with doors at their walls\' edges');
await shot(anna, 'anna-opening-edges');

