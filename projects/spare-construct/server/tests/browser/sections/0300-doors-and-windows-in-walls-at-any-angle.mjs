console.log('\n   Doors and windows in walls at any angle');
// Covers: app/tools/architecture/door.js crates/construct-api/src/cloud/hosting.rs
//   crates/construct-regen/src/hosting.rs crates/construct-regen/src/inserts.rs
//   crates/construct-regen/src/voids.rs app/tools/architecture/family.js crates/construct-families/
//   crates/construct-api/src/cloud/families.rs crates/construct-regen/src/families.rs library/
//   app/tools/architecture/wall.js crates/construct-walls/ crates/construct-api/src/cloud/walls.rs
//   crates/construct-regen/src/walls.rs crates/construct-regen/src/wall_plan.rs
//   crates/construct-regen/src/wall_index.rs crates/construct-regen/src/wall_measure.rs
//   crates/construct-regen/src/joins.rs app/core/shapes.js crates/construct-shapes/ crates/construct-wasm/
//   app/pkg/ server/src/shapes.rs server/src/geometry.rs crates/construct-regen/src/regenerator.rs
//   crates/construct-regen/src/kernel.rs crates/construct-regen/src/kernel/
//   crates/construct-regen/src/stand_in.rs server/shapes-kernel/
// Anna draws a wall at 30 degrees in clear ground below the building and puts a door in
// it with the door tool, and a window of the library with the family tool; Ben sees both standing
// in the wall, and moves the door along it, once Anna has let go, and flips the window to the other
// side of the wall. Both browsers hold the same records and every body each built, the wall's and
// the door's and the window's, is the server's: a page seats what is hosted in a wall at an angle
// as the server's regenerator does. Nobody changes what the other touched in the last 30 s
// without the other letting go first.
await roofHome(anna);
await roofHome(ben);
const angKnown = await anna.evaluate(() => [...window.spare.elements.keys()]);
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForSelector('#pv-side select[data-key="wall-type"]');
const angFromAt = await onPlan(anna, -2400, 8500);
const angToAt = await onPlan(anna, 500, 10150);
// No Shift: Shift holds the next point square to the last (construct-standard 01-the-page.md
// section 7), which would lay the wall along an axis. Her second click is stepped by the angle
// increments from the first, so the wall runs at a whole step of angle, 30 degrees.
// What the snaps marked at each click, said if the wall is not where it should be.
const angMarks = [];
for (const at of [angFromAt, angToAt]) {
  await anna.mouse.move(at.x, at.y, { steps: 3 });
  await anna.waitForTimeout(50);
  angMarks.push(
    await anna.evaluate(() => {
      const mark = document.querySelector('#pv-canvas g.snap-mark');
      return { at: mark ? mark.dataset.at.split(' ').map(Number) : null, said: `${mark ? `${mark.dataset.snap} at ${mark.dataset.at}` : 'no mark'} (tool ${S.tool}, last point ${JSON.stringify(S.pend)})` };
    }),
  );
  await anna.mouse.click(at.x, at.y);
}
await shot(anna, 'anna-angled-wall-drawn');
const angWallOf = (known) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'wall.layered' && !known.includes(p.el.id))?.el.id;
await ben.waitForFunction(angWallOf, angKnown);
const angWall = await ben.evaluate(angWallOf, angKnown);
await anna.keyboard.press('Escape');
await ben.waitForFunction((id) => window.spare.elements.get(id)?.fill?.recipe?.args?.layers, angWall);
const angLine = await ben.evaluate((id) => {
  const args = window.spare.elements.get(id).fill.recipe.args;
  const steps = (text) => Number(String(text).split(':').pop()) / 6400;
  const [sx, sy] = args.start.map(steps);
  const [ex, ey] = args.end.map(steps);
  return { sx, sy, dx: ex - sx, dy: ey - sy };
}, angWall);
const angDegrees = (Math.atan2(angLine.dy, angLine.dx) * 180) / Math.PI;
// Each click lands where the snaps put it (the mark her page showed), or, with no mark, a step of the
// angle increments from the first: either way a wall along neither axis.
const angSteps = (v) => Math.round(v * 6400);
const angOnMarks = angMarks.every((m) => m.at !== null) &&
  angSteps(angLine.sx) === angSteps(angMarks[0].at[0]) && angSteps(angLine.sy) === angSteps(angMarks[0].at[1]) &&
  angSteps(angLine.sx + angLine.dx) === angSteps(angMarks[1].at[0]) && angSteps(angLine.sy + angLine.dy) === angSteps(angMarks[1].at[1]);
const angOffAxes = angSteps(angLine.dx) !== 0 && angSteps(angLine.dy) !== 0;
check(
  angOffAxes && (angOnMarks || (angDegrees > 29 && angDegrees < 31)),
  `Anna's wall runs at ${angDegrees.toFixed(1)} degrees, along neither axis, ${angOnMarks ? 'between the snaps her page marked' : 'on a step of the angle increments'}, and is in Ben's browser (line ${JSON.stringify(angLine)}; at the clicks: ${angMarks.map((m) => m.said).join('; ')})`,
);
const angLength = Math.hypot(angLine.dx, angLine.dy);
const angPoint = (along) => [angLine.sx + (angLine.dx * along) / angLength, angLine.sy + (angLine.dy * along) / angLength];

// Whether what is drawn for `id` stands in the wall's strip, as a page draws it: every corner of it
// (or, for a family, its middle) between the wall's two faces and along its length.
const angInside = (page, id, whole) =>
  page.evaluate(
    ([id, wall, whole]) => {
      const piece = window.spare.elements.get(wall);
      const args = piece.fill.recipe.args;
      const steps = (text) => Number(String(text).split(':').pop()) / 6400;
      const [sx, sy] = args.start.map(steps);
      const [ex, ey] = args.end.map(steps);
      const [dx, dy] = [ex - sx, ey - sy];
      const length = Math.hypot(dx, dy);
      const faces = [steps(args.layers[0].exterior), steps(args.layers.at(-1).interior)];
      const [low, high] = [Math.min(...faces), Math.max(...faces)];
      const points = document
        .querySelector(`g.element[data-id="${id}"] polygon.body`)
        .getAttribute('points')
        .trim()
        .split(/\s+/)
        .map((p) => p.split(',').map(Number));
      const middle = [points.reduce((n, p) => n + p[0], 0) / points.length, points.reduce((n, p) => n + p[1], 0) / points.length];
      return (whole ? points : [middle]).every(([x, y]) => {
        const [px, py] = [x - piece.el.placement.x - sx, y - piece.el.placement.y - sy];
        const along = (px * dx + py * dy) / length;
        const right = (px * dy - py * dx) / length;
        return along >= -2 && along <= length + 2 && right >= low - 2 && right <= high + 2;
      });
    },
    [id, angWall, whole],
  );

// The door tool: the click is the middle of the door. The tool finds the wall on Anna's page, as her
// page has built it from the server's filling (tools/architecture/opening.js, wallAt; wall.js,
// onWall: a wall at an angle is the line of its filled recipe), and a click before that places
// nothing: it says so in a notice. So her page, not only Ben's, holds the wall filled and built
// before she clicks (issue #1551).
const angBuilt = (id) => Boolean(window.spare.elements.get(id)?.fill?.recipe?.args?.layers && window.spare.elements.get(id).shape);
await anna.waitForFunction(angBuilt, angWall);
// Each hosted.place edit Anna's page makes from here, what the server said of it and the entry it
// came back as, for a wait below that times out (as the Dimensions section follows her walls).
await anna.evaluate(() => {
  const places = new Map();
  const sockets = [];
  const hear = (event) => {
    const message = JSON.parse(event.data);
    const place = places.get(message.t === 'entry' ? message.entry.counter : message.counter);
    if (!place || (message.t === 'entry' && message.entry.client !== window.spare.client)) return;
    if (message.t === 'ack') place.ack = message.seq;
    else if (message.t === 'rejected') place.refused = message.reason;
    else if (message.t === 'entry') place.entry = message.entry.failed ? `#${message.entry.seq}, turned back: ${message.entry.failed}` : `#${message.entry.seq}`;
  };
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'hosted.place') {
      const place = places.get(message.counter) ?? { element: message.args.element, sent: 0 };
      place.sent += 1;
      places.set(message.counter, place);
    }
    if (!sockets.includes(this)) {
      sockets.push(this);
      this.addEventListener('message', hear);
    }
    return send.call(this, data);
  };
  window.angPlaces = {
    places,
    done: () => {
      WebSocket.prototype.send = send;
      for (const socket of sockets) socket.removeEventListener('message', hear);
    },
  };
});
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:door"]');
const angDoorClick = await onPlan(anna, ...angPoint(angLength * 0.15));
// What is under the click, as her page has it when the click comes.
const angUnder = await anna.evaluate(([x, y]) => {
  const at = document.elementFromPoint(x, y);
  const control = at?.closest('button,[data-act]');
  if (at?.closest('#pv-canvas')) return 'the plan';
  return control ? `${control.tagName.toLowerCase()}[data-act=${control.dataset.act}]` : at?.id || at?.tagName || 'nothing';
}, [angDoorClick.x, angDoorClick.y]);
await anna.mouse.click(angDoorClick.x, angDoorClick.y);
const angDoorOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'door.single' && p.el.references?.[0]?.element === wall)?.el.id;
// Where Anna's door stands when Ben's page does not hold it: her page's notice, each hosted.place
// edit it made (one made while the page was not connected waits in window.spare.pending and never
// reaches the socket) and what came of it, and the wall as her page holds it.
const angDoorStanding = (wall) => {
  const places = [...window.angPlaces.places.values()];
  for (const edit of window.spare.pending) {
    if (edit.cmd === 'hosted.place' && !places.some((place) => place.element === edit.args.element)) places.push({ element: edit.args.element, sent: 0 });
  }
  const words = places.map((place) => {
    const parts = [place.sent === 0 ? 'not sent' : place.sent > 1 ? `sent ${place.sent} times` : 'sent'];
    if (window.spare.pending.some((edit) => edit.args?.element === place.element)) parts.push('still pending on the page');
    if (place.refused) parts.push(`turned back: ${place.refused}`);
    else if (place.sent) parts.push(place.ack ? `acknowledged as #${place.ack}` : 'not acknowledged');
    if (place.entry) parts.push(`its entry ${place.entry} came`);
    else if (place.sent) parts.push('no entry came');
    parts.push(window.spare.elements.has(place.element) ? 'held on the page' : 'not held on the page');
    return `${place.element}: ${parts.join(', ')}`;
  });
  const piece = window.spare.elements.get(wall);
  const held = piece ? `holds ${wall}, ${piece.fill?.recipe?.args?.layers ? 'filled with layers' : 'not filled with layers'}, ${piece.shape ? 'built' : 'not built'}` : `does not hold ${wall}`;
  const made = places.length ? `made ${places.length === 1 ? 'one hosted.place edit' : `${places.length} hosted.place edits`}: ${words.join('; ')}` : 'made no hosted.place edit';
  return `Anna's page says "${document.getElementById('toast-m')?.textContent ?? ''}", ${made}, and ${held}`;
};
await ben.waitForFunction(angDoorOn, angWall).catch(async (error) => {
  const standing = await anna.evaluate(angDoorStanding, angWall).catch(() => 'where the door stands could not be read');
  throw new Error(`FAILED: Ben's page holds no door in Anna's angled wall (${error.message.split('\n')[0]}). Under her click was ${angUnder}. ${standing}`);
});
await anna.evaluate(() => window.angPlaces.done());
const angDoor = await ben.evaluate(angDoorOn, angWall);
await anna.keyboard.press('Escape');
const angDoorDrawn = (id) => document.querySelector(`g.element[data-id="${id}"] polygon.body`);
await ben.waitForFunction(angDoorDrawn, angDoor);
await anna.waitForFunction(angDoorDrawn, angDoor);
const angAlong = (page, id) => page.evaluate((i) => window.spare.elements.get(i).el.props['@host.along'], id);
const angAlongBefore = await angAlong(ben, angDoor);
check(/^length:q0:/.test(angAlongBefore), "Anna's door is in Ben's browser, hosted on a named face of the angled wall at an offset along it");
// A page draws the door it placed at once, and seats it in the angled wall when its seat comes: give
// each page up to 10 s to draw it seated before reading its corners.
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  let inside = false;
  for (let tries = 0; tries < 50 && !inside; tries += 1) {
    inside = await angInside(page, angDoor, true);
    if (!inside) await page.waitForTimeout(200);
  }
  // What the check measured, when it fails: the door's drawn corners, and the wall's line, faces,
  // placement and the entry its filling and record are from, on this page.
  const seen = inside
    ? ''
    : await page.evaluate(
        ([id, wall]) => {
          const piece = window.spare.elements.get(wall);
          const args = piece?.fill?.recipe?.args ?? {};
          return JSON.stringify({
            door: document.querySelector(`g.element[data-id="${id}"] polygon.body`)?.getAttribute('points'),
            wall: { start: args.start, end: args.end, faces: [args.layers?.[0]?.exterior, args.layers?.at(-1)?.interior], placement: piece?.el?.placement, seq: piece?.seq, filled: piece?.fill?.head, stale: Boolean(piece?.stale) },
          });
        },
        [angDoor, angWall],
      );
  check(inside, `the door stands in its wall, every corner of it, in ${name}'s plan${seen ? ` (${seen})` : ''}`);
}

// The family tool: a window of the library, clicked toward the wall's far end.
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:family"]');
await anna.waitForSelector('#pv-side select[data-key="family-choice"] option', { state: 'attached' });
await anna.locator('#pv-side select[data-key="family-choice"]').selectOption({ label: 'Fixed window' });
await anna.waitForSelector('#pv-side select[data-key="family-type"]');
await anna.locator('#pv-side select[data-key="family-type"]').selectOption({ label: '1200 x 1200' });
const angWindowClick = await onPlan(anna, ...angPoint(angLength * 0.8));
await anna.mouse.click(angWindowClick.x, angWindowClick.y);
const angWindowOn = (wall) =>
  [...window.spare.elements.values()].find((p) => p.el.recipe.op === 'family.instance' && p.el.references?.[0]?.element === wall)?.el.id;
await ben.waitForFunction(angWindowOn, angWall);
const angWindow = await ben.evaluate(angWindowOn, angWall);
await anna.keyboard.press('Escape');
const angParts = ([id]) => document.querySelectorAll(`g.element[data-id="${id}"] polygon.part`).length > 0;
await ben.waitForFunction(angParts, [angWindow]);
await anna.waitForFunction(angParts, [angWindow]);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check(await angInside(page, angWindow, false), `the window stands in its wall, frame and glass, in ${name}'s plan`);
}

// The body each page built for each of the three is the server's, once the server has built it.
const angBodiesMatch = async (label) => {
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    for (const id of [angWall, angDoor, angWindow]) {
      await until(
        async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await page.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
        ([server, here]) => Boolean(server) && server === here,
        `${name}'s page builds ${id} as the server does ${label}`,
      );
    }
  }
  pass(`the wall's, the door's and the window's bodies are the server's in both browsers ${label}`);
};
await angBodiesMatch('where they were placed');
await shot(anna, 'anna-angled-wall');

// Ben moves the door along the wall, 800 mm toward its far end, once Anna holds nothing.
await ben.waitForFunction((id) => !window.spare.claims.has(id), angDoor);
await ben.keyboard.press('Escape');
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const angTailAt = await onPlan(ben, ...angPoint(1000));
const angHeadAt = await onPlan(ben, ...angPoint(1800));
await drag(ben, angDoor, angHeadAt.x - angTailAt.x, angHeadAt.y - angTailAt.y);
await ben.mouse.up();
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.props['@host.along'] !== before, [angDoor, angAlongBefore]);
const angAlongAfter = await angAlong(anna, angDoor);
const angMoved = (Number(angAlongAfter.split(':').pop()) - Number(angAlongBefore.split(':').pop())) / 6400;
check(Math.abs(angMoved - 800) <= 100, `Ben moves the door ${angMoved} mm along the wall, and Anna's page holds it`);
await ben.waitForFunction(([id, along]) => window.spare.elements.get(id).el.props['@host.along'] === along, [angDoor, angAlongAfter]);
await angBodiesMatch('after the move'); // each page has built the door where it now is, as the server did
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(angDoorDrawn, angDoor);
  check(await angInside(page, angDoor, true), `the moved door still stands in its wall, in ${name}'s plan`);
}
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await angBodiesMatch('after the door moved');

// Ben flips the window to the other side of the wall, after Anna has let go of it.
await ben.waitForFunction((id) => !window.spare.claims.has(id), angWindow);
await famPick(ben, angWindow);
const angFaceBefore = await ben.evaluate((id) => window.spare.elements.get(id).el.references[0].name, angWindow);
await ben.click('#pv-side [data-act="stackfamilyflip"]');
await anna.waitForFunction(([id, before]) => window.spare.elements.get(id).el.references[0].name !== before, [angWindow, angFaceBefore]);
pass("Ben flips the window to the wall's other side, and Anna's page holds it");
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(angParts, [angWindow]);
  check(await angInside(page, angWindow, false), `the flipped window still stands in its wall, in ${name}'s plan`);
}
await angBodiesMatch('after the window flipped');
await ben.waitForTimeout(1500);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length > 0) console.log(`      bodies that differ: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, the angled wall's, door's and window's included, matches the server's`);
}
await shot(ben, 'ben-angled-wall');

// A fresh load agrees: the same door and window, seated as the server seats them.
const angFresh = await signIn('anna');
await angFresh.waitForFunction(angParts, [angWindow]);
await angFresh.waitForFunction(angDoorDrawn, angDoor);
for (const id of [angWall, angDoor, angWindow]) {
  await until(
    async () => [(await asAnna(`shape/${id}`)).built?.result?.shape?.body, await angFresh.evaluate((i) => window.spare.elements.get(i)?.shape?.body, id)],
    ([server, here]) => Boolean(server) && server === here,
    `a fresh load builds ${id} as the server does`,
  );
}
await angFresh.waitForTimeout(1500);
const angFreshMismatched = await angFresh.evaluate(() => window.spare.mismatches);
if (angFreshMismatched.length) console.log(`      bodies that differ on the fresh load's page: ${JSON.stringify(angFreshMismatched).slice(0, 4000)}`);
check(angFreshMismatched.length === 0, "a fresh load's bodies, the angled wall's included, match the server's");
pass('a fresh load builds the angled wall, its door and its window as the server does');


