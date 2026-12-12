console.log("\n   The wall tool's Placement panel");
// Covers: app/tools/architecture/wall-place.js app/tools/architecture/wall-draw.js
//   app/tools/architecture/wall-shapes.js app/tools/architecture/wall.js app/tools/architecture/room.js
// The wall tool's Placement panel as construct-standard 02, part B has it (plan job 25.28), on the
// tool deck of the section before. Anna draws a rectangle of walls and places a room in it. Place
// by room places a wall along every side of the room's boundary, inside it: four walls, each
// starting at a corner of the room's loop and running to the next, on their exterior finish face.
// Place by segment, the pointer near the rectangle's outer face, shows the wall to come, dashed,
// and a click places it against that face, its body away from the wall. With either up, the
// location line, Chain, Offset and Radius grey out. The ribbon still runs only real commands.
const wpPlan = 'VP-wt';
const wpLevel = 'WT-L';
await anna.click('#browser [data-act="stackview"]:has(span:text-is("Tool deck plan"))');
await anna.waitForFunction((view) => window.spare.openView === view && Boolean(document.querySelector('#pv-canvas svg')), wpPlan);
// The plan is the deck's once the page holds the deck's elements and draws no other: the plan before
// it stays drawn until they come.
await anna.waitForFunction(
  (level) => window.spare.level === level && [...document.querySelectorAll('#pv-canvas g.element[data-id]')].every((g) => window.spare.elements.has(g.dataset.id)),
  wpLevel,
);
const wpWalls = () => anna.evaluate(() => [...window.spare.elements.values()].filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op)).map((p) => p.el.id));
// The walls made since `known`, once there are `count`, with their recipes as filled and props.
const wpNew = async (known, count, what) => {
  const came = await anna
    .waitForFunction(
      ([before, n]) => [...window.spare.elements.values()].filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op) && !before.includes(p.el.id) && p.fill?.recipe?.args?.layers).length === n,
      [known, count],
      { timeout: 30000 },
    )
    .then(() => true, () => false);
  const walls = await anna.evaluate(
    (before) =>
      [...window.spare.elements.values()]
        .filter((p) => ['wall.layered', 'wall.arc'].includes(p.el.recipe.op) && !before.includes(p.el.id))
        .map((p) => ({ id: p.el.id, props: p.el.props, args: p.el.recipe.args, filled: p.fill?.recipe?.args ?? null })),
    known,
  );
  if (!came) throw new Error(`FAILED: ${what}: ${count} new walls (${walls.length} came; the page says ${await anna.evaluate(() => document.querySelector('#pv-side .note.bad, #toast-m')?.textContent ?? 'nothing')})`);
  return walls;
};
const wpSteps = (stored) => Number(String(stored).split(':').pop());
// A point as the wall was sent it (its recipe's own), in millimetres; the page sends points to a
// hundredth of a millimetre, so a corner is the same within that.
const wpAt = (point) => point.map((v) => wpSteps(v) / 6400);
const wpSame = (a, b) => Math.abs(a[0] - b[0]) <= 0.01 && Math.abs(a[1] - b[1]) <= 0.01;
const wpOnFace = (wall) => Object.values(wall.props).some((v) => String(v).includes('exterior-finish-face'));
const wpTool = async () => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
  await anna.waitForFunction(() => S.tool === 'wall' && !S.pend && Boolean(document.querySelector('#optbar [data-key="wall-chain"]')));
  await wallTopAsBefore(anna);
};
const wpWay = async (way) => {
  await anna.click(`#ribbon [data-rb-body="tool"] [data-act="stackwallway"][data-a="${way}"]`);
  await anna.waitForFunction((w) => window.spare.wallTool.shape === w, way);
};

// 1. The panel, and what greys out with it.
await wpTool();
const wpPanels = await anna.evaluate(() => {
  const tab = RB.cfg.contextual.find((t) => t.id === 'tool');
  return { panels: tab.panels.map((p) => p.label), placement: tab.panels.find((p) => p.label === 'Placement')?.items.flatMap((i) => i.stack ?? [i]).map((i) => i.label) };
});
check(wpPanels.panels.slice(-2).join() === 'Draw,Placement' && wpPanels.placement?.join() === 'Place by room,Place by segment', `the wall tool's tab ends with Draw, then Placement: Place by room, Place by segment (${JSON.stringify(wpPanels)})`);
await wpWay('room');
const wpGreyed = await anna.evaluate(() => ['wall-line', 'wall-chain', 'wall-offset', 'wall-radius-on', 'wall-radius', 'wall-top', 'wall-join'].map((key) => document.querySelector(`#optbar [data-key="${key}"]`)?.disabled));
check(wpGreyed.slice(0, 5).every(Boolean) && !wpGreyed[5] && !wpGreyed[6], `with Place by room up, the location line, Chain, Offset and Radius grey out; the top and the join status do not (${wpGreyed})`);
check((await anna.evaluate(() => window.spare.ribbonUnbacked())).length === 0, 'every entry of the tab, the Placement panel too, runs something real');

// 2. A rectangle of walls, and a room in it.
await wpWay('rect');
let wpKnown = await wpWalls();
await clickModel(anna, 1000, 1000);
await clickModel(anna, 5000, 4000);
const wpRect = await wpNew(wpKnown, 4, 'the rectangle');
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:room"]');
await anna.waitForFunction(() => S.tool === 'room');
const wpRoomsBefore = await anna.evaluate(() => [...window.spare.elements.values()].filter((p) => p.el.kind === 'room').map((p) => p.el.id));
await clickModel(anna, 3000, 2500);
const wpRoom = await anna
  .waitForFunction(
    (before) => {
      const room = [...window.spare.elements.values()].find((p) => p.el.kind === 'room' && !before.includes(p.el.id) && p.fill?.room?.state === 'enclosed');
      return room && { id: room.el.id, loops: room.fill.recipe.args.loops.map((loop) => loop.map((c) => c.at)) };
    },
    wpRoomsBefore,
    { timeout: 30000 },
  )
  .then((handle) => handle.jsonValue());
check(wpRoom.loops.length === 1 && wpRoom.loops[0].length === 4, `the room in the rectangle is enclosed by its four walls (${JSON.stringify(wpRoom.loops)})`);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// 3. Place by room.
await wpTool();
await wpWay('room');
wpKnown = await wpWalls();
await clickModel(anna, 2000, 3000);
const wpByRoom = await wpNew(wpKnown, 4, 'Place by room');
const wpLoop = wpRoom.loops[0].map((at) => at.map((v) => Number(v) / 6400));
const wpRuns = wpByRoom.map((w) => [wpAt(w.args.start), wpAt(w.args.end)]);
const wpCorner = (point) => wpLoop.findIndex((corner) => wpSame(corner, point));
check(wpRuns.every(([start, end]) => wpCorner(start) >= 0 && wpCorner(end) >= 0) && new Set(wpRuns.map(([start]) => wpCorner(start))).size === 4, `Place by room places a wall along each side of the room's loop, corner to corner (${JSON.stringify(wpRuns)} on ${JSON.stringify(wpLoop)})`);
check(wpRuns.every(([start, end]) => wpCorner(end) === (wpCorner(start) + 1) % 4), 'each runs the way the loop runs, so its body is inside the room');
check(wpByRoom.every(wpOnFace), 'each has its exterior finish face on the boundary');
await shot(anna, 'anna-wall-place-room');

// 4. Place by segment, against the rectangle's outer face along y = 1000.
// Drawn on its centreline from 1000, 1000 to 5000, 1000, its exterior (its right) toward lower y.
const wpHost = wpRect.find((w) => wpSame(wpAt(w.args.start), [1000, 1000]) && wpSame(wpAt(w.args.end), [5000, 1000]));
const wpFace = 1000 - wpSteps(wpHost.filled.layers[0].exterior) / 6400;
await wpWay('segment');
const wpHover = await onPlan(anna, 3000, wpFace - 60);
await anna.mouse.move(wpHover.x, wpHover.y);
await anna.waitForSelector('#pv-canvas [data-wall-placing]', { state: 'attached' });
pass('the pointer near the face, the wall to come is drawn dashed along it');
wpKnown = await wpWalls();
await anna.mouse.click(wpHover.x, wpHover.y);
const [wpBySegment] = await wpNew(wpKnown, 1, 'Place by segment');
const [wpS, wpE] = [wpAt(wpBySegment.args.start), wpAt(wpBySegment.args.end)];
const wpY = [wpS[1], wpE[1]];
const wpX = [wpS[0], wpE[0]];
check(wpY.every((y) => Math.abs(y - wpFace) < 0.01) && wpOnFace(wpBySegment), `Place by segment places a wall on the face, at y ${wpFace}, on its exterior finish face (${JSON.stringify({ wpX, wpY })})`);
check(wpX[0] > wpX[1], `it runs against the wall's way, so its body is on the side away from the wall (${wpX})`);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => S.tool === 'select');

// The walls and the room are taken away again by the page's Delete, so the sections after see the deck as it was.
const wpDrawn = await anna.evaluate(
  (level) => [...window.spare.elements.values()].filter((p) => (p.el.kind === 'wall' || p.el.kind === 'room') && (p.el.props['@level'] === level || p.el.props['@top.level'] === level)).map((p) => p.el.id),
  wpLevel,
);
for (const id of wpDrawn) {
  await anna.evaluate((one) => select(one), id);
  await anna.waitForFunction((one) => S.sel === one, id);
  await anna.evaluate(() => ACT.stackdelete());
  await anna.waitForFunction((one) => !window.spare.elements.has(one), id, { timeout: 30000 });
}
pass(`the ${wpDrawn.length} walls and the room placed on the tool deck are deleted again`);
await anna.evaluate(() => Object.assign(window.spare.wallTool, { shape: 'line', hover: null }));
