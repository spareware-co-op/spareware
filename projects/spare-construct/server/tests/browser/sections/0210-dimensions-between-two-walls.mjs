console.log('\n   Dimensions, between two walls');
// Covers: app/tools/architecture/dimension.js crates/construct-dimensions/
//   crates/construct-api/src/cloud/dimensions.rs crates/construct-api/src/cloud/dimensions/
//   app/tools/project/views.js crates/construct-views/ crates/construct-api/src/cloud/views.rs
//   server/src/plan.rs crates/construct-drawing/ crates/construct-styles/ app/tools/architecture/wall.js
//   crates/construct-walls/ crates/construct-api/src/cloud/walls.rs crates/construct-regen/src/walls.rs
//   crates/construct-regen/src/wall_plan.rs crates/construct-regen/src/wall_index.rs
//   crates/construct-regen/src/wall_measure.rs crates/construct-regen/src/joins.rs
// Both people have Level 1's working plan open: a dimension belongs to one view. Anna draws two
// vertical walls south of the building and dimensions them with the dimension tool, picking each
// wall at the side she means and then the place for the line; both browsers draw the line, its
// witness lines and the value the server worked out. She drags the line and Ben sees it move. Ben
// drags one wall and both browsers show the new value. Ben deletes that wall: both show the warning,
// naming it, and no value; his undo puts the wall back and the value with it. Anna deletes the
// dimension, and the walls go.
const dimView = madeView.id;
for (const page of [anna, ben]) {
  await page.click(viewLeaf('Level 1 working plan'));
}
const dimLines = '#pv-canvas g.dim[data-kind="dimension"]';
const dimText = `${dimLines} text.dimt[data-segment]`;
const dimListing = async () => (await asAnna(`views/${dimView}/dimensions`)).dimensions;
const dimWallsBefore = await wallsOf(anna);
// Anna's two walls are the ones her page's two wall.draw edits name. Her page's socket is listened
// to from here: each wall.draw it sends is noted, with what the server says of it (its
// acknowledgement, or the words it turned it back with) and the entry it comes back as. A wait for
// "two walls her page did not hold before" timed out once on a fast runner and said nothing of why
// (#1530): this one waits for the walls her edits made, and a wait that times out says where each
// stands. Of the walls her page did not hold before, each page must then hold her two and no other.
await anna.evaluate(() => {
  const draws = new Map();
  const sockets = [];
  const hear = (event) => {
    const message = JSON.parse(event.data);
    const draw = draws.get(message.t === 'entry' ? message.entry.counter : message.counter);
    if (!draw || (message.t === 'entry' && message.entry.client !== window.spare.client)) return;
    if (message.t === 'ack') draw.ack = message.seq;
    else if (message.t === 'rejected') draw.refused = message.reason;
    else if (message.t === 'entry') {
      draw.entry = message.entry.seq;
      if (message.entry.failed) draw.refused = message.entry.failed;
      draw.record = message.entry.changes.find((change) => change.piece === draw.element)?.after;
    }
  };
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    const message = JSON.parse(data);
    if (message.t === 'op' && message.cmd === 'wall.draw') {
      const draw = draws.get(message.counter) ?? { counter: message.counter, element: message.args.element, sent: 0 };
      draw.sent += 1;
      draws.set(message.counter, draw);
    }
    if (!sockets.includes(this)) {
      sockets.push(this);
      this.addEventListener('message', hear);
    }
    return send.call(this, data);
  };
  window.dimDraws = {
    draws,
    done: () => {
      WebSocket.prototype.send = send;
      for (const socket of sockets) socket.removeEventListener('message', hear);
    },
  };
});
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
// Each point is clicked on the plan itself, so the click waits until nothing else is over it. For
// 3.8 s after the floors section turns Anna's crossing boundary back, its notice is over the plan's
// lower middle with a "Send a report" button that takes clicks. On a fast run the second wall's end
// landed on that button, never reached the plan, and the wall was never drawn (#1530).
const onThePlan = async (page, x, y) => {
  const at = await onPlan(page, x, y);
  const plan = page.locator('#pv-canvas');
  const box = await plan.boundingBox();
  await plan.click({ position: { x: at.x - box.x, y: at.y - box.y } });
};
for (const x of [7000, 11000]) {
  await onThePlan(anna, x, 8700);
  await onThePlan(anna, x, 10100);
}
await anna.keyboard.press('Escape');
// Where each of Anna's walls stands on a page whose wait timed out. On her page: each wall.draw
// edit it made, whether it was sent (one made while the page was not connected waits in
// window.spare.pending and never reaches the socket), what the server said of it (the
// acknowledgement of a resend carries the page's latest seq, not the edit's own) and the entry it
// came back as. On either page: whether it holds the wall, filled with its layers, what it asked
// the server for of it (window.spare.asking keeps each answer's status once it has come, so an ask
// still on its way is "not answered"), and any other wall it holds that was not there before.
const dimStanding = ({ ids, before }) => {
  const said = (what, path) => {
    const answers = window.spare.asking.filter((asked) => asked.path === path).map((asked) => asked.status);
    return answers.length ? `${what} answered ${answers.join(', ')}` : `${what} not answered`;
  };
  const filled = (piece) =>
    piece.fill?.recipe?.args?.layers ? 'filled with layers' : `not filled with layers${piece.fill?.failed ? ` (${piece.fill.failed.code}: ${piece.fill.failed.message})` : ''}`;
  const mine = Boolean(window.dimDraws);
  const draws = mine ? [...window.dimDraws.draws.values()] : ids.map((element) => ({ element }));
  if (mine) {
    for (const edit of window.spare.pending) {
      if (edit.cmd === 'wall.draw' && !window.dimDraws.draws.has(edit.counter)) draws.push({ counter: edit.counter, element: edit.args.element, sent: 0 });
    }
  }
  const words = draws.map((draw) => {
    const parts = [];
    if (mine) {
      parts.push(draw.sent === 0 ? 'not sent' : draw.sent > 1 ? `sent ${draw.sent} times` : 'sent');
      if (window.spare.pending.some((edit) => edit.counter === draw.counter)) parts.push('still pending on the page');
      if (draw.sent) parts.push(draw.ack ? (draw.sent > 1 ? `acknowledged (latest seq ${draw.ack})` : `acknowledged as #${draw.ack}`) : 'not acknowledged');
      if (draw.refused) parts.push(`turned back: ${draw.refused}`);
      else if (draw.entry) parts.push(`its entry #${draw.entry} came`, said('its record', `record/${draw.record}`));
      else if (draw.sent) parts.push('no entry came');
    }
    const piece = window.spare.elements.get(draw.element);
    parts.push(piece ? 'held on the page' : 'not held on the page', said('its filling', `filled/${draw.element}`));
    if (piece) parts.push(filled(piece));
    return `${draw.element}: ${parts.join(', ')}`;
  });
  const others = [...window.spare.elements.values()]
    .filter((piece) => piece.el.recipe.op === 'wall.layered' && !before.includes(piece.el.id) && !draws.some((draw) => draw.element === piece.el.id))
    .map((piece) => `${piece.el.id} (${filled(piece)})`);
  const whose = mine ? `Anna's page made ${draws.length} wall.draw ${draws.length === 1 ? 'edit' : 'edits'}` : "Ben's page";
  const held = others.length ? `. Other walls it holds that were not there before: ${others.join(', ')}` : '';
  return `${words.length ? `${whose}: ${words.join('; ')}` : whose}${held}`;
};
const dimWhereNot = 'where the walls stand could not be read';
await anna
  .waitForFunction(() => {
    const ids = new Set([...window.dimDraws.draws.values()].map((draw) => draw.element));
    return ids.size === 2 && [...ids].every((id) => window.spare.elements.get(id)?.el.recipe.op === 'wall.layered' && Boolean(window.spare.elements.get(id).fill?.recipe?.args?.layers));
  })
  .catch(async (error) => {
    const standing = await anna.evaluate(dimStanding, { ids: [], before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: Anna's page does not hold her two walls, filled with their layers (${error.message.split('\n')[0]}). ${standing}`);
  });
const dimIds = await anna.evaluate(() => [...new Set([...window.dimDraws.draws.values()].map((draw) => draw.element))]);
await ben
  .waitForFunction((ids) => ids.every((id) => window.spare.elements.get(id)?.el.recipe.op === 'wall.layered' && Boolean(window.spare.elements.get(id).fill?.recipe?.args?.layers)), dimIds)
  .catch(async (error) => {
    const standing = await ben.evaluate(dimStanding, { ids: dimIds, before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: Ben's page does not hold Anna's two walls, filled with their layers (${error.message.split('\n')[0]}). ${standing}`);
  });
await anna.evaluate(() => window.dimDraws.done());
// Of the walls Anna's page did not hold before, each page holds her two and no other: a wall that
// came to a page late, or one more drawn, is named here (the wait for "two new walls" it replaces
// timed out on one).
for (const [page, whose] of [
  [anna, "Anna's page"],
  [ben, "Ben's page"],
]) {
  const others = await page.evaluate(
    ({ ids, before }) =>
      [...window.spare.elements.values()].filter((piece) => piece.el.recipe.op === 'wall.layered' && !before.includes(piece.el.id) && !ids.includes(piece.el.id)).map((piece) => piece.el.id),
    { ids: dimIds, before: dimWallsBefore },
  );
  if (others.length) {
    const standing = await page.evaluate(dimStanding, { ids: dimIds, before: dimWallsBefore }).catch(() => dimWhereNot);
    throw new Error(`FAILED: ${whose} holds, besides Anna's two walls, ${others.length === 1 ? 'a wall' : 'walls'} it did not hold before: ${others.join(', ')}. ${standing}`);
  }
}
const [dimWallA, dimWallB] = (
  await anna.evaluate((ids) => ids.map((id) => [id, Number(window.spare.elements.get(id).el.recipe.args.start[0].split(':').pop()) / 6400]), dimIds)
)
  .sort((a, b) => a[1] - b[1])
  .map((found) => found[0]);
pass("Anna draws two vertical walls, 4000 mm apart, and both browsers have them");

// The tool: picking a wall by the side nearer the click; the palette lists what is picked.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:dim"]').click();
await anna.waitForSelector('#pv-side select[data-key="dim-layout"]');
check((await anna.locator('#pv-side select[data-key="dim-layout"]').inputValue()) === 'horizontal', 'the dimension tool offers a horizontal dimension to begin with');
const pickAt = async (page, id, fraction) => {
  const found = await box(page, id);
  const at = [found.x + found.width * fraction, found.y + found.height / 2];
  await page.mouse.click(...at);
  return { at: at.map(Math.round), box: [found.x, found.y, found.width, found.height].map(Math.round) };
};
const dimFirstPick = await pickAt(anna, dimWallA, 0.85);
await anna.waitForSelector('#pv-canvas g.dim-pick[data-pick="0"]').catch(async (error) => {
  // What the click met, so a miss says why (diagnostics only).
  const seen = await anna.evaluate(
    ([x, y, id]) => ({
      under: document.elementsFromPoint(x, y).slice(0, 4).map((el) => `${el.localName}.${String(el.className?.baseVal ?? el.className)} in ${el.closest('[data-id]')?.dataset.id ?? 'nothing'}`),
      tool: S.tool,
      built: Boolean(window.spare.elements.get(id)?.shape),
      picks: document.querySelector('#pv-side [data-dim-picks]')?.textContent ?? null,
      notice: document.getElementById('toast-m')?.textContent ?? '',
    }),
    [...dimFirstPick.at, dimWallA],
  );
  throw new Error(`FAILED: a click on ${dimWallA} picks it for the dimension (${error.message.split(String.fromCharCode(10))[0]}; clicked ${JSON.stringify(dimFirstPick)}; ${JSON.stringify(seen)})`);
});
await pickAt(anna, dimWallB, 0.15);
await anna.waitForSelector('#pv-canvas g.dim-pick[data-pick="1"]');
const picked = await anna.locator('#pv-side [data-dim-picks] li').allTextContents();
check(
  picked.length === 2 && picked[0].includes(dimWallA) && picked[1].includes(dimWallB) && picked.every((words) => /face of/.test(words)),
  "Anna picks the near side of each wall, and the palette says which faces she has picked",
);
await clickModel(anna, 9000, 8350);
await anna.waitForSelector(dimLines);
await ben.waitForSelector(dimLines);
const dimId = await anna.locator(dimLines).getAttribute('data-dim');
check((await ben.locator(dimLines).getAttribute('data-dim')) === dimId, "Anna's dimension is the same one in Ben's browser");
const dimValue = (page) => page.locator(dimText).first().textContent();
await anna.waitForFunction((at) => document.querySelector(at)?.textContent, dimText);
await ben.waitForFunction((at) => document.querySelector(at)?.textContent, dimText);
const dimListed = await dimListing();
check(
  dimListed.length === 1 && dimListed[0].segments.length === 1 && dimListed[0].references.length === 2,
  "the server lists one dimension with one segment between two references",
);
check(
  (await dimValue(anna)) === dimListed[0].segments[0].text && (await dimValue(ben)) === dimListed[0].segments[0].text,
  "both browsers show the value the server worked out: the page works out nothing",
);
const dimFirst = await dimValue(anna);
// The walls' lines are 4000 mm apart; a near face is half a wall's thickness off its line, so the clear distance is a little less.
const dimBase = parseFloat(dimFirst);
check(dimFirst === `${dimBase} mm` && dimBase > 3500 && dimBase < 4000, `the distance between the picked faces of walls 4000 mm apart, less their thickness (${dimFirst})`);
check(
  (await anna.locator(`${dimLines} line.dim-w`).count()) === 2 && (await anna.locator(`${dimLines} line.dim-tick`).count()) === 2,
  'drawn with a witness line and a tick at each wall',
);
await shot(anna, 'anna-dimension');

// Anna lets go of the tool, picks the dimension by its line and drags the line up; Ben sees it move.
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => document.querySelector('#pv-canvas svg') && !document.querySelector('#pv-side select[data-key="dim-layout"]'));
// A free click is taken where the pointer is (no rounding, as the other program does): the line is
// within a few millimetres of 8350, at the same place in both browsers.
const dimAt = await anna.locator(dimLines).getAttribute('data-line');
check(Math.abs(Number(dimAt) - 8350) < 50, `the line is where Anna clicked, near 8350 (${dimAt})`);
check((await ben.locator(dimLines).getAttribute('data-line')) === dimAt, `and at ${dimAt} in Ben's browser`);
// A line has no height for the browser to find: it is picked where the model puts it.
const [lineX, lineY] = await onScreen(anna, 9000, Number(dimAt));
const [liftX, liftY] = await onScreen(anna, 9000, 8150);
await anna.mouse.move(lineX, lineY);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) {
  await anna.mouse.move(lineX + ((liftX - lineX) * i) / 10, lineY + ((liftY - lineY) * i) / 10);
  await anna.waitForTimeout(16);
}
// Where the snaps put the line as she lets go: the snap her page marks there, if one is in reach.
await anna.waitForTimeout(50);
const dimSnap = await anna.evaluate(() => document.querySelector('#pv-canvas g.snap-mark')?.dataset.at ?? null);
await anna.mouse.up();
await anna.waitForFunction(([at, was]) => document.querySelector(at)?.dataset.line !== was, [dimLines, dimAt]);
const dimMoved = await anna.locator(dimLines).getAttribute('data-line');
await ben.waitForFunction(([at, now]) => document.querySelector(at)?.dataset.line === now, [dimLines, dimMoved]);
const dimSnapY = dimSnap === null ? null : Number(dimSnap.split(' ')[1]);
check(
  dimSnapY === null ? Math.abs(Number(dimMoved) - 8150) < 50 : Math.round(Number(dimMoved) * 6400) === Math.round(dimSnapY * 6400),
  dimSnapY === null
    ? `the line is where Anna let go, near 8150 (${dimMoved})`
    : `the line is where Anna let go, on the snap her page marked there (${dimSnap}): ${dimMoved}`,
);
check((await dimValue(ben)) === dimFirst, "Anna drags the dimension's line, and Ben's browser draws it there, its value unchanged");
const dimStored = (await dimListing())[0].layout.y;
check(dimStored === `length:q0:${Math.round(Number(dimMoved) * 6400)}`, `and the server stores the line there (${dimStored})`);
await anna.waitForSelector(`${dimLines}[data-picked="yes"]`);
check((await anna.locator('#pv-side [data-dim-segment="0"]').textContent()) === dimFirst, "the palette reads the same value");

// Ben drags the second wall to the right; both show the new value.
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await ben.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
const wallBefore = await position(ben, dimWallB);
await drag(ben, dimWallB, 40, 0);
await ben.mouse.up();
await ben.waitForFunction(([id, x]) => Number(document.querySelector(`g.element[data-id="${id}"]`)?.dataset.x) !== x, [dimWallB, wallBefore[0]]);
await ben.waitForFunction(() => window.spare.pending.length === 0);
const wallAfter = await position(ben, dimWallB);
const shift = wallAfter[0] - wallBefore[0];
check(shift > 0, "Ben drags the right-hand wall to the right");
// A free drag moves the wall by what the pointer moved (no rounding on the page, piece A157), so the
// move may hold a part of a millimetre: the server shows the new distance in the model's units, to
// their whole millimetre.
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, before]) => [undefined, before].indexOf(document.querySelector(at)?.textContent) < 0, [dimText, dimFirst]);
}
const widerValue = (await dimListing())[0].segments[0].text;
check(
  widerValue === `${parseFloat(widerValue)} mm` && Math.abs(parseFloat(widerValue) - (dimBase + shift)) <= 0.5,
  `the server's new value ${widerValue} is the first distance plus the wall's move of ${shift} mm`,
);
// Each browser comes to show the server's value (a page may still draw the one before for a moment).
for (const [page, who] of [[anna, 'Anna'], [ben, 'Ben']]) {
  await page
    .waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [dimText, widerValue], { timeout: 10000 })
    .catch(() => null);
  const shown = await page.locator(dimText).textContent();
  check(shown === widerValue, `${who}'s browser shows ${widerValue}, the server's new value, and not a number worked out on the page (it shows ${shown})`);
}

// Ben deletes the wall: the dimension keeps its other reference and says what is wrong.
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await ben.keyboard.press('Delete');
for (const page of [anna, ben]) {
  await page.waitForFunction((at) => Number(document.querySelector(at)?.dataset.warnings) > 0, dimLines);
  await page.waitForFunction((at) => !document.querySelector(at), dimText);
}
pass("Ben deletes the wall; both browsers draw the dimension with no value and a mark for its warning");
await anna.waitForSelector('#pv-side [data-dim-warnings] li');
check(
  (await anna.locator('#pv-side [data-dim-warnings] li').first().textContent()).includes(dimWallB),
  "Anna's palette names the wall that is gone, in the server's words",
);
await ben.waitForFunction(() => window.spare.steps.undo?.cmd === 'element.delete');
await ben.locator('#qat [data-act="stackundo"]:not([aria-disabled="true"])').click();
for (const page of [anna, ben]) {
  await page.waitForFunction(([at, text]) => document.querySelector(at)?.textContent === text, [dimText, widerValue]);
  await page.waitForFunction((at) => Number(document.querySelector(at)?.dataset.warnings) === 0, dimLines);
}
pass("Ben's undo puts the wall back, and both browsers show the value again with no warning");

// Anna deletes the dimension with the Delete key; then the walls go, each by the person holding it.
await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
await anna.keyboard.press('Delete');
for (const page of [anna, ben]) await page.waitForFunction((at) => !document.querySelector(at), dimLines);
pass("Anna deletes the dimension with the Delete key and it goes from Ben's browser too");
check((await dimListing()).length === 0, 'and the server lists none');
await ben.waitForFunction((id) => document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await pickAt(ben, dimWallB, 0.5);
await ben.keyboard.press('Delete');
await anna.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), dimWallB);
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await pickAt(anna, dimWallA, 0.5);
await anna.keyboard.press('Delete');
await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), dimWallA);
await ben.click('#browser [data-act="view"][data-a="l1"]');
pass('both walls are deleted, and the plan is as it was before the dimension');
