console.log('\n   Text notes: the server lays the lines out, both browsers draw them in its font');
// Covers: app/tools/annotate/text.js crates/construct-text/ crates/construct-api/src/cloud/text.rs
//   server/src/fonts.rs app/tools/project/views.js crates/construct-views/
//   crates/construct-api/src/cloud/views.rs server/src/plan.rs crates/construct-drawing/
//   crates/construct-styles/
// Anna writes a note in Level 1's plan by dragging a box for its width (on paper, at the view's
// scale) and typing, then makes the width exactly 15 mm. The server breaks it into lines with the
// advances of Roboto, which both pages load as their own font; the lines are checked by hand
// against the font (2.5 mm text: "hello wide" is 4475 thousandths of 16,000 steps), and both
// browsers draw those lines, in that font, in the size and place the view's scale gives. She edits
// the words in place, makes the style bold (a different file, wider advances) and larger, and
// changes the view's scale: the lines never change and the drawing follows. She adds a leader that
// ends on a door Ben then drags: the end goes with the wall in both browsers. She drags the note
// and deletes it.
const txView = 'VP-1';
// An answer that is not the listing fails the wait at once with its status, the request's ID (the
// server's lines for it carry that ID) and the start of what came back: the page's text tool does
// not ask again after one either.
const txUntil = (page, path, source) =>
  page.waitForFunction(
    async ([url, test]) => {
      const answer = await fetch(url);
      const text = await answer.text();
      try {
        if (!answer.ok) throw new Error('not a 2xx answer');
        // eslint-disable-next-line no-eval
        return eval(test)(JSON.parse(text));
      } catch (e) {
        throw new Error(`${url} answered HTTP ${answer.status} (request ${answer.headers.get('x-request-id')}): ${text.slice(0, 300)} (${e.message})`);
      }
    },
    [`${model}/${path}`, source],
    { polling: 250 },
  );
const txListing = () => asAnna(`views/${txView}/text`);
const txGroup = '#pv-canvas g.note.own';
const txSteps = (text) => Number(text.split(':').pop());
const txMm = (text) => txSteps(text) / 6400;
// What a page drew of the note: each line's words, place, size, weight and the width the browser
// gave it in the font it loaded.
const txDrawn = (page) =>
  page.locator(`${txGroup} text.note-text`).evaluateAll((texts) =>
    texts.map((t) => ({
      text: t.textContent,
      x: Number(t.getAttribute('x')),
      y: Number(t.getAttribute('y')),
      size: t.style.fontSize,
      weight: t.style.fontWeight,
      family: t.style.fontFamily,
      width: t.getComputedTextLength(),
    })),
  );
const txServerLines = async () => (await txListing()).notes[0].laid.lines.map((l) => l.text).join('|');
const txSame = async (words) => {
  const lines = await txServerLines();
  for (const page of [anna, ben]) {
    await page.waitForSelector(`${txGroup}[data-lines="${lines}"]`);
  }
  pass(words);
};
// The browser's own width of line `index` is `expected` plan millimetres (the server's measure), within 3; read until it is,
// since a width is only there once the page has laid the text out in the font.
const txWidthIs = (page, index, expected) =>
  page.waitForFunction(
    ([i, e]) => {
      const t = document.querySelectorAll('#pv-canvas g.note.own text.note-text')[i];
      return Boolean(t) && Math.abs(t.getComputedTextLength() - e) < 3;
    },
    [index, expected],
  );
// A page has drawn the leader's last point where (x, y) is.
const txLeaderAt = (page, [x, y]) =>
  page.waitForFunction(([px, py]) => {
    const line = document.querySelector('#pv-canvas g.note.own polyline.note-leader');
    if (!line) return false;
    const [ex, ey] = line.getAttribute('points').split(' ').at(-1).split(',').map(Number);
    return Math.abs(ex - px) < 0.2 && Math.abs(ey - py) < 0.2;
  }, [x, y]);

for (const page of [anna, ben]) {
  await page.click(viewLeaf('Level 1 plan'));
  await page.waitForFunction((v) => window.spare.openView === v, txView);
}
await anna.evaluate((v) => window.spare.edit('view.set', { view: v, scale: 100 }), txView);
await txUntil(ben, 'views', `(l) => l.find((v) => v.id === "${txView}").scale === 100`);
for (const page of [anna, ben]) {
  await page.waitForFunction((v) => window.spare.views?.find((view) => view.id === v)?.scale === 100, txView);
}
await anna.keyboard.press('Escape');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Annotate' }).click();
await anna.locator('#ribbon [data-rb-body="ann"] [data-act="dtool"][data-a="architecture:text"]').click();
await anna.waitForSelector('#hint b:text-is("Text:")');
const txFrom = await onPlan(anna, 6000, 9200);
const txTo = await onPlan(anna, 7500, 9800);
await anna.mouse.move(txFrom.x, txFrom.y);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(txFrom.x + ((txTo.x - txFrom.x) * i) / 10, txFrom.y + ((txTo.y - txFrom.y) * i) / 10);
await anna.mouse.up();
await anna.waitForSelector('#note-edit');
await anna.locator('#note-edit').fill('hello wide world');
await anna.locator('#note-edit').press('Control+Enter');
await anna.waitForSelector(txGroup);
await ben.waitForSelector(txGroup);
const txMade = await txListing();
check(
  txMade.notes.length === 1 && txMade.styles.length === 1 && txMade.styles[0].font === 'Roboto' && txMade.fonts.includes('Roboto') && txMade.laid_out,
  'Anna types a note and the model gets a style in Roboto for it: the server lists one note, laid out',
);
check(Math.abs(txMm(txMade.notes[0].width) - 15) < 0.5, `dragging a box 1500 mm wide at 1:100 gives a wrap width of 15 mm on paper (${txMm(txMade.notes[0].width)} mm)`);
await shot(anna, 'anna-text-note');

// The width exactly, from the palette; then the lines are the font's, worked out by hand.
await anna.waitForSelector('#pv-side input[data-key="note-width"]');
await anna.locator('#pv-side input[data-key="note-width"]').fill('15');
await anna.locator('#pv-side input[data-key="note-width"]').press('Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].width === "length:q0:96000" && l.notes[0].laid.lines.length === 2');
const txLaid = (await txListing()).notes[0].laid;
check(txLaid.lines.map((l) => l.text).join('|') === 'hello wide|world', 'at 15 mm the server breaks "hello wide world" after "wide": 17.98 mm do not fit');
check(
  txLaid.lines[0].width === 'length:q0:71600' && txLaid.lines[1].width === 'length:q0:39488',
  "the lines are 71,600 and 39,488 steps wide: 4475 and 2468 thousandths of the 16,000 steps of 2.5 mm, from Roboto's advances",
);
check(
  txLaid.line_height === 'length:q0:18752' && txLaid.height === 'length:q0:37504' && txLaid.width === 'length:q0:96000',
  'a line is 1172 thousandths of the size, 18,752 steps, and the box 37,504 high and 96,000 wide',
);
await txSame('both browsers draw the lines the server laid out: hello wide, world');
await anna.waitForFunction(() => document.fonts.check("400 16px 'Roboto'"));
await ben.waitForFunction(() => document.fonts.check("400 16px 'Roboto'"));
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(() => [...document.querySelectorAll('#pv-canvas g.note.own text.note-text')].every((t) => t.getComputedTextLength() > 0));
  const drawn = await txDrawn(page);
  check(
    drawn.length === 2 && drawn.every((t) => t.size === '250px' && t.family.includes('Roboto') && t.weight === '400'),
    `${who}'s page draws 2.5 mm text at 1:100 as 250 mm in Roboto`,
  );
  check(Math.abs(drawn[1].y - drawn[0].y - 293) < 0.2, `${who}'s second line is one line height, 293 mm at 1:100, below the first`);
  await txWidthIs(page, 0, 1118.75);
  await txWidthIs(page, 1, 617);
  pass(`${who}'s browser sets the words in the font it was given at the width the server measured (1118.75 and 617 mm, within 3 mm)`);
}

// She types in the note in place (a double click on it, with the select tool) and Ben sees the words.
await anna.keyboard.press('Escape');
const txHit = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.dblclick(txHit.x + txHit.width / 2, txHit.y + txHit.height / 2);
await anna.waitForSelector('#note-edit');
check((await anna.locator('#note-edit').inputValue()) === 'hello wide world', "a double click opens the note's words in place");
await anna.locator('#note-edit').fill('hello wide world\nsecond paragraph here');
await anna.locator('#note-edit').press('Control+Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].lines.length === 2');
await txSame('the new words are laid out by the server and drawn by both browsers as it broke them');

// Bold is another file of the font: the first line is 4550 thousandths wide, not 4475.
await anna.locator('#pv-side input[data-key^="style-bold:"]').check();
await txUntil(anna, `views/${txView}/text`, '(l) => l.styles[0].bold === true && l.notes[0].laid.lines[0].width === "length:q0:72800"');
await txSame('the style made bold: the server measures in Roboto Bold, 72,800 steps for "hello wide", and both browsers draw the same lines');
for (const page of [anna, ben]) {
  await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontWeight === '700');
  // The bold file is a font of its own: measured once the browser has it.
  await page.waitForFunction(() => document.fonts.check("700 16px 'Roboto'") && [...document.querySelectorAll('#pv-canvas g.note.own text.note-text')].every((t) => t.getComputedTextLength() > 0));
  await txWidthIs(page, 0, 1137.5);
  pass('the bold line is 1137.5 mm wide in the browser, within 3 mm: the width the server measured');
}

// The size on paper is the style's; the view's scale turns it into the plan's millimetres.
await anna.locator('#pv-side input[data-key^="style-size:"]').fill('5');
await anna.locator('#pv-side input[data-key^="style-size:"]').press('Enter');
await txUntil(anna, `views/${txView}/text`, '(l) => l.styles[0].size === "length:q0:32000"');
await txSame('the style at 5 mm: both browsers draw the lines the server broke at that size');
for (const page of [anna, ben]) await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontSize === '500px');
const txLinesAt100 = await txServerLines();
await anna.evaluate((v) => window.spare.edit('view.set', { view: v, scale: 50 }), txView);
await txUntil(ben, 'views', `(l) => l.find((v) => v.id === "${txView}").scale === 50`);
for (const page of [anna, ben]) {
  await page.waitForFunction((v) => window.spare.views?.find((view) => view.id === v)?.scale === 50, txView);
}
for (const page of [anna, ben]) await page.waitForFunction(() => document.querySelector('#pv-canvas g.note.own text.note-text')?.style.fontSize === '250px');
check((await txServerLines()) === txLinesAt100, 'the view at 1:50: the same lines (they are on paper), drawn half the size on the plan');

// A leader on an element: it follows the element when the element moves. The door D-101 is placed
// by its own placement, which a drag changes (a wall's ends are its recipe's, not its placement).
const txEl = 'D-101';
const txElPlacement = (page) =>
  page.evaluate((id) => {
    const { x, y } = window.spare.elements.get(id).el.placement;
    return [x, y];
  }, txEl);
await anna.keyboard.press('Escape');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
const txBox = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.click(txBox.x + txBox.width / 2, txBox.y + txBox.height / 2);
await anna.waitForSelector('#pv-side [data-act="stacktextleaderadd"]');
await anna.click('#pv-side [data-act="stacktextleaderadd"]');
const txElBox = await box(anna, txEl);
await anna.mouse.click(txElBox.x + txElBox.width / 2, txElBox.y + txElBox.height / 2);
await txUntil(anna, `views/${txView}/text`, `(l) => l.notes[0].leaders.length === 1 && l.notes[0].leaders[0].element === "${txEl}"`);
const txLeader = async () => (await txListing()).notes[0].leaders[0];
const txEnd = async () => (await txLeader()).points.at(-1).map(txMm);
check((await txLeader()).follows === true, 'the leader ends on the door and follows it');
const txEndBefore = await txEnd();
const txPlaceBefore = await txElPlacement(anna);
for (const page of [anna, ben]) await txLeaderAt(page, txEndBefore);
pass('both browsers draw the leader to the point the server lists');

// Ben drags the door; the end of Anna's leader goes with it.
await ben.keyboard.press('Escape');
await drag(ben, txEl, 0, 60);
await ben.mouse.up();
await ben.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(
  ([id, x, y]) => {
    const { x: px, y: py } = window.spare.elements.get(id).el.placement;
    return px !== x || py !== y;
  },
  [txEl, ...txPlaceBefore],
);
// The drag sends its moves as it goes: read once the door and the end have stopped.
let txPlaceAfter = await txElPlacement(anna);
let txEndAfter = await txEnd();
for (let tries = 0, still = 0; tries < 100 && still < 4; tries += 1) {
  await anna.waitForTimeout(250);
  const place = await txElPlacement(anna);
  const end = await txEnd();
  still = place[1] === txPlaceAfter[1] && end[1] === txEndAfter[1] ? still + 1 : 0;
  txPlaceAfter = place;
  txEndAfter = end;
}
const txMoved = [txPlaceAfter[0] - txPlaceBefore[0], txPlaceAfter[1] - txPlaceBefore[1]];
check(txMoved[1] > 100, `Ben drags the door ${txMoved[1]} mm`);
check(
  Math.abs(txEndAfter[0] - txEndBefore[0] - txMoved[0]) < 0.01 && Math.abs(txEndAfter[1] - txEndBefore[1] - txMoved[1]) < 0.01,
  "the leader's end moved exactly as far as the door did, in the server's listing",
);
for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
  await txLeaderAt(page, txEndAfter);
  pass(`${who}'s browser draws the leader's end where the door took it`);
}

// She drags the note by its box; the anchor moves by whole millimetres and Ben's page draws it there.
const txAnchorBefore = (await txListing()).notes[0];
const txAt = await boxOf(anna.locator(`${txGroup} rect.note-hit`), 'the note');
await anna.mouse.move(txAt.x + txAt.width / 2, txAt.y + txAt.height / 2);
await anna.mouse.down();
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(txAt.x + txAt.width / 2 + 6 * i, txAt.y + txAt.height / 2 - 3 * i);
await anna.mouse.up();
await txUntil(anna, `views/${txView}/text`, `(l) => l.notes[0].x !== "${txAnchorBefore.x}"`);
const txAnchorAfter = (await txListing()).notes[0];
check(txMm(txAnchorAfter.x) > txMm(txAnchorBefore.x) && txMm(txAnchorAfter.y) < txMm(txAnchorBefore.y), 'dragging the note moves its anchor right and up, as the pointer went');
for (const page of [anna, ben]) {
  await page.waitForFunction(([x, y]) => {
    const g = document.querySelector('#pv-canvas g.note.own');
    return g && Math.abs(Number(g.dataset.x) - x) < 0.01 && Math.abs(Number(g.dataset.y) - y) < 0.01;
  }, [txMm(txAnchorAfter.x), txMm(txAnchorAfter.y)]);
}
pass('both browsers draw the note at the anchor the server holds');

// The leader goes, then the note with the Delete key.
await anna.click('#pv-side [data-act="stacktextleaderremove"]');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes[0].leaders.length === 0');
await anna.keyboard.press('Delete');
await txUntil(anna, `views/${txView}/text`, '(l) => l.notes.length === 0 && l.styles.length === 1');
for (const page of [anna, ben]) await page.waitForSelector(txGroup, { state: 'detached' });
pass('Anna deletes the note with the Delete key: it goes from both browsers and its style stays');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  check(mismatched.length === 0, `every body ${name}'s page built, after the text notes, matches the server's`);
}

