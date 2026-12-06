console.log("\n   A person's own outline, drawn in the Profiles dialog");
// Covers: app/tools/project/profile-outline.js app/tools/project/profiles.js server/src/profiles.rs
//   crates/construct-profiles/ crates/construct-api/src/cloud/profiles.rs crates/construct-curtain/
//   crates/construct-api/src/cloud/curtains.rs
// A person's own outline, drawn on the sheet in the Profiles dialog. The New profile form offers
// every kind the server lists, the person's own outline among them, and choosing it shows an empty
// sheet. Anna clicks six corners of an ell on it: each lands on a whole millimetre and has its row
// of two fields, and the sheet draws the outline closed. She types corners' places: the server
// reads each as a size is read, `-12.5` and `0.03 m` coming back in its spelling, and words that
// are no length are refused in the server's words with the corner left where it was. She names
// the profile and makes it: the server lists it with her six corners and its box, and both dialogs
// draw it on its own sheet. A new outline started from the ell is the ell's corners; Clear, Undo
// and Redo work on the sheet alone. She drags a corner: only the sheet and the corner's fields are
// drawn again while it moves; she sets the outline, and dragging a corner away and back leaves
// Set outline off. She takes a corner out and sets it again; an outline of two corners is refused
// in the server's words. Two corners typed 12.7 mm and 25.4 mm across, a corner added between
// them lands at 19.05 mm exactly. The sheet zooms by its buttons and by the wheel. A draft not
// sent is kept when the dialog closes, the page asks before it is left, and As it is listed asks
// before letting it go. With no tool drawing corners, the form does not offer an own outline and
// the ell says it is not changed here. A square clicked clockwise away from the middle is set, and
// the draft comes back as the server keeps it, moved to its middle and anticlockwise. A rectangle
// changed to an own outline starts from its own corners. A curtain wall whose mullions are made
// from the outline is built by both pages as the server builds it, body and finest display. Only
// Anna changes anything here.
const owHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await owHome(anna);
await owHome(ben);
const owLevel = { level: 'OW-L', name: 'Outline deck', elevation: '100000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), owLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === owLevel.level), 'the outline deck level is made');
const owCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
const owShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${owLevel.level}"]`).click();
  await owCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, owLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, owLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await owShowLevel(anna);
await owShowLevel(ben);

const owSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const owListing = () => asAnna('profiles');
const owBefore = await owListing();
const owOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackprofiles"]').click();
  await page.waitForSelector(`${manager} [data-key="new-profile-kind"]`);
};
await owOpenDialog(anna);
const owOffered = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.value));
check(
  owSame(owOffered, owBefore.kinds.map((k) => k.shape)) && owOffered.includes('own'),
  "the New profile form offers every kind the server lists, a person's own outline among them",
);

// What a dialog shows of the outline drafted under `key` ('' is the new profile form's).
const owSheet = (key) => `${manager} svg[data-outline-sheet="${key}"]`;
const owDrawn = (page, key) =>
  page.evaluate(
    ([sheet, key]) => {
      const svg = document.querySelector(sheet);
      const root = document.querySelector(`#stack-manage [data-outline="${key}"]`);
      if (!svg || !root) return null;
      return {
        sheet: Number(svg.dataset.sheet),
        view: svg.getAttribute('viewBox'),
        handles: [...svg.querySelectorAll('[data-outline-corner]')].map((c) => [Number(c.getAttribute('cx')), Number(c.getAttribute('cy'))]),
        path: svg.querySelector('[data-outline-path]')?.getAttribute('d') ?? null,
        rows: [...root.querySelectorAll('[data-outline-row]')].map((row) => [...row.querySelectorAll('input')].map((input) => input.value)),
      };
    },
    [owSheet(key), key],
  );
// The place on the screen of a point of the sheet, in millimetres from its middle.
const owAt = async (page, key, [u, v]) => {
  await page.locator(owSheet(key)).scrollIntoViewIfNeeded();
  const found = await boxOf(page.locator(owSheet(key)), 'the sheet');
  const sheet = Number(await page.locator(owSheet(key)).getAttribute('data-sheet'));
  return [found.x + (u / sheet + 0.5) * found.width, found.y + (0.5 - v / sheet) * found.height];
};
const owRows = (corners) => corners.map(([u, v]) => [`${u} mm`, `${v} mm`]);
const owPath = (corners) => `M${corners.map(([u, v]) => `${u} ${-v}`).join('L')}Z`;
const owUntilDrawn = async (page, key, ok, label) => {
  let drawn = null;
  for (let tries = 0; tries < 300; tries += 1) {
    drawn = await owDrawn(page, key);
    if (drawn && ok(drawn)) return drawn;
    await page.waitForTimeout(100);
  }
  // What the sheet showed last, so a wait that ends says how far the outline got.
  throw new Error(`FAILED: ${label} (the sheet shows ${JSON.stringify(drawn && { rows: drawn.rows, sheet: drawn.sheet })})`);
};
const owKey = (page, key) => page.locator(`${manager} [data-key="${key}"]`);
const owType = async (key, text) => {
  await owKey(anna, key).fill(text);
  await owKey(anna, key).press('Enter');
};
// The server's own words for text that is no length, read as the page's corners are.
const owWordsFor = (text) =>
  anna.evaluate(([url, typed]) => fetch(`${url}/profiles/length?typed=${encodeURIComponent(typed)}`).then((r) => r.json()).then((v) => v.error ?? null), [model, text]);

// Her own outline chosen: an empty sheet, 100 mm across.
await owKey(anna, 'new-profile-kind').selectOption('own');
await anna.waitForSelector(owSheet(''));
const owEmpty = await owDrawn(anna, '');
check(
  owEmpty.sheet === 100 && owEmpty.view === '-50 -50 100 100' && owEmpty.handles.length === 0 && owEmpty.rows.length === 0 && owEmpty.path === null,
  'choosing it shows an empty sheet 100 mm across, with no corner yet',
);

// Six corners of an ell, clicked in turn.
const owEll = [[-30, -30], [30, -30], [30, -10], [-10, -10], [-10, 30], [-30, 30]];
for (const [index, corner] of owEll.entries()) {
  const [x, y] = await owAt(anna, '', corner);
  await anna.mouse.click(x, y);
  await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === index + 1, `the sheet has ${index + 1} corners after as many clicks`);
}
const owClicked = await owDrawn(anna, '');
check(
  owSame(owClicked.rows, owRows(owEll)) && owSame(owClicked.handles, owEll.map(([u, v]) => [u, -v])) && owClicked.path === owPath(owEll),
  'Anna clicks six corners of an ell: each lands on a whole millimetre, has its row of two fields, and the sheet draws the outline closed',
);

// Corners' places, typed and read by the server as a size is.
await owType('outline-u::3', '-12.5');
const owTyped = owEll.map(([u, v], i) => (i === 3 || i === 4 ? [-12.5, v] : [u, v]));
await owUntilDrawn(anna, '', (drawn) => drawn.rows[3][0] === '-12.5 mm', "the fourth corner's row shows the server's reading of what she typed");
await owType('outline-u::4', '-12.5 mm');
// The field holds what she typed at once; the draft takes it when the server has read it, and the
// sheet shows it there.
const owExact = await owUntilDrawn(anna, '', (drawn) => drawn.rows[4][0] === '-12.5 mm' && drawn.handles[4][0] === -12.5, "the fifth corner's row shows what she typed, and the sheet draws it there");
check(owSame(owExact.rows, owRows(owTyped)) && owExact.path === owPath(owTyped), 'she types two corners 12.5 mm from the middle: their rows and the sheet show them there');
await owType('outline-u::1', '0.03 m');
await owUntilDrawn(anna, '', (drawn) => drawn.rows[1][0] === '30 mm', "the second corner's row shows 0.03 m as the server spells it");
pass('a place typed in metres is read by the server: 0.03 m is the 30 mm it was, and the corner stays');
await owType('outline-u::4', 'a long way');
const owNewProblem = `${manager} [data-problem="new-profile"]`;
await anna.waitForSelector(owNewProblem);
const owRefusedWords = await owWordsFor('a long way');
check(
  Boolean(owRefusedWords) && (await anna.locator(owNewProblem).textContent()).includes(owRefusedWords) && owSame((await owDrawn(anna, '')).rows, owRows(owTyped)),
  "words that are no length are refused in the server's words under the form, and the corner stays where it was",
);

// Named and made: the server lists it with her corners, and both dialogs draw it on its sheet.
await owKey(anna, 'new-profile-name').fill('Deck ell');
await owKey(anna, 'new-profile-make').click();
const owOf = (listing) => listing.profiles.find((p) => p.name === 'Deck ell');
const owMade = owOf(await until(owListing, (listing) => owOf(listing), 'the server lists the ell'));
check(
  owMade.shape.shape === 'own' && owSame(owMade.shape.outline, owRows(owTyped)) && owMade.width === '60 mm' && owMade.depth === '60 mm' && owMade.outline[0].length === 6,
  'she names it and makes it: the server lists it with her six corners as typed, 60 mm by 60 mm',
);
const owId = owMade.id;
await owOpenDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(owSheet(owId));
  const drawn = await owDrawn(page, owId);
  check(owSame(drawn.rows, owRows(owTyped)) && drawn.path === owPath(owTyped) && drawn.sheet === 100, `${name}'s dialog draws the ell on its own sheet, 100 mm across, with a row for each corner`);
}
const owNew = await owDrawn(anna, '');
check(owNew.rows.length === 0 && (await owKey(anna, 'new-profile-name').inputValue()) === '', "Anna's form is empty again, its sheet too");
check(await owKey(anna, `outline-set:${owId}`).isDisabled(), 'Set outline waits until the outline differs from what is listed');

// A new outline started from the ell's, then cleared, the clearing undone and done again.
const owCount = (await owListing()).profiles.length;
const owEllRing = owMade.outline[0].map(([u, v]) => [`${u / 6400} mm`, `${v / 6400} mm`]);
await owKey(anna, 'outline-from:').selectOption(owId);
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 6, "the form's sheet starts from the ell");
check(owSame((await owDrawn(anna, '')).rows, owEllRing), "a new outline started from the ell is the ell's six corners, as the server lists its outline");
await owKey(anna, 'outline-clear:').click();
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 0, 'Clear takes every corner out');
await owKey(anna, 'outline-undo:').click();
await owUntilDrawn(anna, '', (drawn) => owSame(drawn.rows, owEllRing), 'Undo puts the six corners back');
await owKey(anna, 'outline-redo:').click();
await owUntilDrawn(anna, '', (drawn) => drawn.rows.length === 0, 'Redo clears them again');
check(
  (await owKey(anna, 'outline-redo:').isDisabled()) && !(await owKey(anna, 'outline-undo:').isDisabled()) && (await owListing()).profiles.length === owCount,
  "Clear, Undo and Redo work on the sheet's draft alone: the corners come back and go again, and nothing is sent",
);

// A corner dragged: only the sheet and its fields are drawn again while it moves; then set.
const owFrom = await owAt(anna, owId, [30, -10]);
const owTo = await owAt(anna, owId, [30, -20]);
await anna.mouse.move(owFrom[0], owFrom[1]);
await anna.mouse.down();
await anna.evaluate((key) => {
  document.querySelector(`#stack-manage [data-key="${key}"]`).dataset.mark = 'kept';
}, `profile-name:${owId}`);
await anna.mouse.move((owFrom[0] + owTo[0]) / 2, (owFrom[1] + owTo[1]) / 2, { steps: 4 });
await anna.mouse.move(owTo[0], owTo[1], { steps: 4 });
const owMidDrag = await anna.evaluate(
  ([name, field, sheet]) => ({
    mark: document.querySelector(`#stack-manage [data-key="${name}"]`)?.dataset.mark ?? null,
    field: document.querySelector(`#stack-manage [data-key="${field}"]`)?.value ?? null,
    handle: Number(document.querySelector(`${sheet} [data-outline-corner="2"]`)?.getAttribute('cy')),
  }),
  [`profile-name:${owId}`, `outline-v:${owId}:2`, owSheet(owId)],
);
await anna.mouse.up();
check(
  owMidDrag.mark === 'kept' && owMidDrag.field === '-20 mm' && owMidDrag.handle === 20,
  "while she drags the third corner the sheet and its two fields follow, and the rest of the dialog is not drawn again",
);
const owDragged = owTyped.map(([u, v], i) => (i === 2 ? [30, -20] : [u, v]));
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)), 'the third corner is where she dragged it');
check((await owListing()).profiles.find((p) => p.id === owId).shape.outline[2][1] === '-10 mm', 'Anna drags the third corner 10 mm down: its row follows, and nothing is sent yet');
await owKey(anna, `outline-set:${owId}`).click();
await until(owListing, (listing) => owSame(listing.profiles.find((p) => p.id === owId).shape.outline, owRows(owDragged)), 'the server holds the dragged outline');
await owUntilDrawn(ben, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)) && drawn.path === owPath(owDragged), "Ben's sheet shows the dragged outline");
pass("Set outline sends it: the server holds the corner where she dragged it, and Ben's sheet shows it");

// A corner dragged away and back: the draft is what is listed, so Set outline stays off.
await anna.waitForFunction((set) => document.querySelector(set)?.disabled === true && window.spare.pending.length === 0, `${manager} [data-key="outline-set:${owId}"]`);
const owCorner0 = await owAt(anna, owId, [-30, -30]);
const owAway = await owAt(anna, owId, [-20, -20]);
const owDragOn = async (from, to) => {
  await anna.mouse.move(from[0], from[1]);
  await anna.mouse.down();
  await anna.mouse.move(to[0], to[1], { steps: 4 });
  await anna.mouse.up();
};
await owDragOn(owCorner0, owAway);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows[0], ['-20 mm', '-20 mm']), 'the first corner is where she dragged it');
await anna.waitForSelector(`${manager} section[data-profile="${owId}"] [data-outline-unsent]`);
check(owSame(await owAt(anna, owId, [-20, -20]), owAway), 'when the dialog says the outline drawn is not set yet, the sheet stays where it was under her pointer');
await owDragOn(owAway, owCorner0);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owDragged)), 'the first corner is back where it was');
check(
  (await owKey(anna, `outline-set:${owId}`).isDisabled()) && (await owKey(anna, `outline-again:${owId}`).isDisabled()) && !(await owKey(anna, `outline-undo:${owId}`).isDisabled()),
  'a corner dragged away and back leaves the outline as listed: Set outline and As it is listed stay off, and Undo has both drags',
);

// A corner taken out, then the outline set.
await owKey(anna, `outline-remove:${owId}:3`).click();
const owFive = owDragged.filter((_, i) => i !== 3);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owRows(owFive)), 'the sheet has five corners');
await owKey(anna, `outline-set:${owId}`).click();
const owHeld = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === owId).shape.outline.length === 5, 'the server holds five corners')).profiles.find((p) => p.id === owId);
check(owHeld.outline[0].length === 5 && owHeld.width === '60 mm' && owHeld.depth === '60 mm', 'she takes the fourth corner out and sets the outline: the server holds its five corners');
const owKept = owHeld.shape.outline;
await owUntilDrawn(ben, owId, (drawn) => owSame(drawn.rows, owKept), "Ben's sheet shows the five corners");

// Two corners: refused in the server's words; As it is listed asks, then draws it as listed.
await anna.waitForFunction((set) => document.querySelector(set)?.disabled === true && window.spare.pending.length === 0, `${manager} [data-key="outline-set:${owId}"]`);
for (const left of [4, 3, 2]) {
  await owKey(anna, `outline-remove:${owId}:0`).click();
  await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === left, `the sheet has ${left} corners`);
}
await owKey(anna, `outline-set:${owId}`).click();
const owProblem = `${manager} section[data-profile="${owId}"] [data-problem="profile-edit"]`;
await anna.waitForSelector(owProblem);
check(
  /it has 2 corners, and an outline has at least 3/.test(await anna.locator(owProblem).textContent()) &&
    owSame((await owListing()).profiles.find((p) => p.id === owId).shape.outline, owKept),
  "an outline of two corners is refused in the server's words, in the profile's own part, and the server holds it as it was",
);
const owLetGo = async () => {
  await owKey(anna, `outline-again:${owId}`).click();
  await anna.waitForSelector(`${manager} [data-outline-asking]`);
  await owKey(anna, `outline-lose:${owId}`).click();
  await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owKept), 'the draft is let go, and the five corners drawn again');
};
await owKey(anna, `outline-again:${owId}`).click();
await anna.waitForSelector(`${manager} [data-outline-asking]`);
await owKey(anna, `outline-keep:${owId}`).click();
await anna.waitForSelector(`${manager} [data-outline-asking]`, { state: 'detached' });
check((await owDrawn(anna, owId)).rows.length === 2, 'As it is listed asks first: Keep it keeps her two corners');
await owLetGo();
pass('As it is listed asks first, and Lose it draws it again as the server holds it');

// Two corners typed 12.7 mm and 25.4 mm across, and one added between them: on the grid, exactly.
await owType(`outline-u:${owId}:0`, '12.7 mm');
await owUntilDrawn(anna, owId, (drawn) => drawn.rows[0][0] === '12.7 mm' && drawn.handles[0][0] === 12.7, 'the first corner is 12.7 mm across, on the sheet too');
await owType(`outline-u:${owId}:1`, '25.4 mm');
await owUntilDrawn(anna, owId, (drawn) => drawn.rows[1][0] === '25.4 mm' && drawn.handles[1][0] === 25.4, 'the second corner is 25.4 mm across, on the sheet too');
await owKey(anna, `outline-pick:${owId}:0`).click();
await owKey(anna, `outline-add:${owId}`).click();
const owAdded = await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === 6, 'a corner is added');
check(
  owSame(owAdded.rows[1], ['19.05 mm', owKept[0][1]]),
  'Add a corner puts one after the corner picked, halfway to the next on the grid: between 12.7 mm and 25.4 mm it is 19.05 mm exactly',
);

// The sheet zoomed, by its buttons and by the wheel.
const owSheetIs = (across) => owUntilDrawn(anna, owId, (drawn) => drawn.sheet === across, `the sheet is ${across} mm across`);
await owKey(anna, `outline-zoom-out:${owId}`).click();
await owSheetIs(200);
await owKey(anna, `outline-zoom-in:${owId}`).click();
await owSheetIs(100);
check(await owKey(anna, `outline-zoom-in:${owId}`).isDisabled(), 'Zoom out shows 200 mm across and Zoom in 100 mm again, the nearest');
const owMiddle = await owAt(anna, owId, [0, 0]);
await anna.mouse.move(owMiddle[0], owMiddle[1]);
await anna.mouse.wheel(0, 120);
await owSheetIs(200);
await anna.mouse.wheel(0, 120);
const owWide = await owSheetIs(500);
check(owWide.view === '-250 -250 500 500' && owWide.rows.length === 6, 'the wheel over the sheet zooms it out, to 500 mm across, with the same corners drawn smaller');

// A draft not sent: kept when the dialog closes, asked about before the page is left.
await owCloseDialog(anna);
await owOpenDialog(anna);
await anna.waitForSelector(`${manager} section[data-profile="${owId}"] [data-outline-unsent]`);
check(owSame((await owDrawn(anna, owId)).rows, owAdded.rows), 'closing the dialog loses nothing: opened again, the draft is there, saying it is not set');
const owLeaving = () =>
  anna.evaluate(() => {
    const leaving = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(leaving);
    return leaving.defaultPrevented;
  });
check(await owLeaving(), 'leaving the page with a draft not sent is asked about first');
await owLetGo();
check(!(await owLeaving()), 'with the draft let go, the page is left without asking');

// With no tool drawing corners: no own outline is offered, and the ell is not changed here.
const owUndrawn = await anna.evaluate(async (id) => {
  const tool = await import('/tools/project/profiles.js');
  const { renderManage } = await import('/core/dialogs.js');
  const kept = tool.sizeEditors.get('corners');
  tool.sizeEditors.delete('corners');
  renderManage();
  const seen = {
    offered: [...document.querySelectorAll('#stack-manage [data-key="new-profile-kind"] option')].map((o) => o.value),
    kinds: [...document.querySelectorAll(`#stack-manage [data-key="profile-kind:${id}"] option`)].map((o) => o.value),
    undrawn: document.querySelector(`#stack-manage section[data-profile="${id}"] [data-profile-undrawn]`)?.textContent ?? null,
    sheet: Boolean(document.querySelector(`#stack-manage svg[data-outline-sheet="${id}"]`)),
  };
  tool.sizeEditors.set('corners', kept);
  renderManage();
  return seen;
}, owId);
check(
  !owUndrawn.offered.includes('own') && owUndrawn.offered.length === owBefore.kinds.length - 1 && owUndrawn.undrawn === 'Not changed here' && !owUndrawn.sheet && owSame(owUndrawn.kinds.filter((k) => k === 'own'), ['own']),
  'with no tool drawing corners, the form offers every kind but the own outline, and the ell is listed with its corners not changed here',
);
await anna.waitForSelector(owSheet(owId));

// A square clicked clockwise away from the middle: set, and drawn again as the server keeps it.
await owKey(anna, `outline-clear:${owId}`).click();
await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === 0, "the ell's sheet is cleared");
const owClockwise = [[0, 0], [0, 20], [40, 20], [40, 0]];
for (const [index, corner] of owClockwise.entries()) {
  const [x, y] = await owAt(anna, owId, corner);
  await anna.mouse.click(x, y);
  await owUntilDrawn(anna, owId, (drawn) => drawn.rows.length === index + 1, `the cleared sheet has ${index + 1} corners`);
}
await owKey(anna, `outline-set:${owId}`).click();
const owSquare = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === owId).shape.outline.length === 4, 'the server holds the square')).profiles.find((p) => p.id === owId);
const owMoved = owRows([[-20, -10], [-20, 10], [20, 10], [20, -10]]);
const owTwice = (ring) => ring.reduce((sum, [u, v], n) => sum + u * ring[(n + 1) % ring.length][1] - ring[(n + 1) % ring.length][0] * v, 0);
check(
  !owSame(owSquare.shape.outline, owRows(owClockwise)) &&
    owSame([...owSquare.shape.outline].sort(), [...owMoved].sort()) &&
    owTwice(owSquare.outline[0]) > 0 &&
    owSquare.width === '40 mm' && owSquare.depth === '20 mm',
  'a square clicked clockwise away from the middle is kept by the server about its middle and anticlockwise',
);
await owUntilDrawn(anna, owId, (drawn) => owSame(drawn.rows, owSquare.shape.outline), "the draft is drawn again as the server keeps it");
check(await owKey(anna, `outline-set:${owId}`).isDisabled(), "after Set outline the sheet shows the server's outline, moved and turned the other way, and Set outline is off again");

// A rectangle changed to an own outline starts from its own corners.
const owCopySection = `${manager} section[data-profile="${pfCopy.id}"]`;
await anna.locator(`${owCopySection} [data-key="profile-kind:${pfCopy.id}"]`).selectOption('own');
await anna.waitForSelector(owSheet(`kind:${pfCopy.id}`));
const owRectangle = (await owListing()).profiles.find((p) => p.id === pfCopy.id);
const owStart = owRectangle.outline[0].map(([u, v]) => [`${u / 6400} mm`, `${v / 6400} mm`]);
check(
  owSame((await owDrawn(anna, `kind:${pfCopy.id}`)).rows, owStart) && owRectangle.shape.shape === 'rectangle',
  "picking an own outline for the rectangle copy drafts its four corners, the rectangle's own, and sends nothing yet",
);
await anna.locator(`${owCopySection} [data-key="profile-rekind:${pfCopy.id}"]`).click();
const owNowOwn = (await until(owListing, (listing) => listing.profiles.find((p) => p.id === pfCopy.id)?.shape.shape === 'own', 'the server holds the copy as an own outline')).profiles.find((p) => p.id === pfCopy.id);
check(owSame(owNowOwn.shape.outline, owStart) && owNowOwn.width === '60 mm' && owNowOwn.depth === '160 mm', 'changed to an own outline, the copy keeps the rectangle\'s corners, 60 mm by 160 mm');
await anna.waitForSelector(owSheet(pfCopy.id));
check(!(await owLeaving()), 'no draft is left unsent');
await shot(anna, 'anna-outline');
await owCloseDialog(anna);
await owCloseDialog(ben);

// A curtain wall whose mullions are made from the outline: both pages build it as the server does.
const owCurtainType = {
  type: 'OW-type',
  name: 'Ell mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: { 'interior-vertical': { profile: owId, material: 'timber-douglas-fir' } },
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), owCurtainType);
await until(() => asAnna('curtain-types'), (view) => view.types.some((t) => t.id === owCurtainType.type), 'the curtain wall type made from the outline is listed');
const owWall = 'OW-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [owWall, owCurtainType.type, owLevel.level],
);
const owParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(owParts, [owWall, 3, 2]);
// The server's build and each page's own, the body and the finest display, as the profiles section compares them.
const owServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${owWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? pfCanon({ body, display: view.display }) : null;
};
const owPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, owWall);
  return built?.body && built.display ? pfCanon(built) : null;
};
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  let same = false;
  for (let tries = 0; tries < 300 && !same; tries += 1) {
    const here = await owPageBuild(page);
    same = here !== null && here === (await owServerBuild());
    if (!same) await page.waitForTimeout(200);
  }
  check(same, `${name}'s page builds a curtain wall whose two mullions are made from the outline as the server does, its body and its finest display`);
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the outline, matches the server's`);
}
