console.log('\n   Lines drawn with an offset in sketch mode');
// Covers: app/tools/architecture/sketch-mode.js crates/construct-shapes/src/sketch_line.rs
// As the other program's 2027, read on 12 Dec 2026 (construct-standard 04, F): Line's options are
// Offset and Chain. With Offset 500 each line lies 500 to the left of the way it is drawn on
// screen, a chain's lines meeting at their corners, the last meeting the first as the loop closes:
// a square drawn clockwise comes out 500 larger all round, drawn anticlockwise 500 smaller. Once a
// line is drawn the status bar adds "Space Bar toggles offset direction." (two spaces between its
// sentences, after "(SZ) to close loop." once there are two), and Space puts the offset on the other
// side. Cancel asks to discard the Floor, and Yes leaves nothing made.
const offsetPaths = (page) =>
  page.evaluate(() => [...document.querySelectorAll('#pv-canvas [data-sketch-line]')].map((line) => line.getAttribute('d')).sort());
const offsetElements = await anna.evaluate(() => window.spare.elements.size);
await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:floor"]');
await anna.locator('#ribbon [role="tab"]', { hasText: 'Create Floor Boundary' }).waitFor();
await anna.click('#ribbon [data-act="stacksketchdraw"][data-a="line"]');
await hintIs(anna, 'Click to enter line start point.');
const lineOffsetBox = anna.locator('#ribbon input[data-key="sketch-line-offset"]');
check(
  (await lineOffsetBox.inputValue()) === '0' && (await anna.locator('#ribbon input[data-key="sketch-chain"]').count()) === 1,
  "Line's options are Offset, 0 at first, and Chain",
);
await lineOffsetBox.fill('500');
await lineOffsetBox.press('Enter');

// Clockwise on screen: right, down, left, up, closed on its first corner.
let offsetAt = await onPlan(anna, 7500, -2000);
await anna.mouse.click(offsetAt.x, offsetAt.y);
await hintIs(anna, 'Enter line end point.');
offsetAt = await onPlan(anna, 9000, -2000);
await anna.mouse.click(offsetAt.x, offsetAt.y);
await hintIs(anna, 'Enter line end point.  Space Bar toggles offset direction.');
offsetAt = await onPlan(anna, 9000, -500);
await anna.mouse.click(offsetAt.x, offsetAt.y);
await hintIs(anna, 'Enter line end point.  (SZ) to close loop.  Space Bar toggles offset direction.');
await floorClicks(anna, [[7500, -500], [7500, -2000]]);
await hintIs(anna, 'Click to enter line start point.');
check(
  (await sketchLinesAre(anna, 4)) &&
    JSON.stringify(await offsetPaths(anna)) ===
      JSON.stringify(['M7000,-2500L9500,-2500', 'M9500,-2500L9500,0', 'M9500,0L7000,0', 'M7000,0L7000,-2500'].sort()),
  'a 1500 square drawn clockwise with Offset 500 is 2500 square, 500 larger all round, its corners met',
);

// Anticlockwise on screen: down, right, up, left.
await floorClicks(anna, [[7500, -2000], [7500, -500], [9000, -500], [9000, -2000], [7500, -2000]]);
await hintIs(anna, 'Click to enter line start point.');
const offsetSquares = [
  ...['M7000,-2500L9500,-2500', 'M9500,-2500L9500,0', 'M9500,0L7000,0', 'M7000,0L7000,-2500'],
  ...['M8000,-1500L8000,-1000', 'M8000,-1000L8500,-1000', 'M8500,-1000L8500,-1500', 'M8500,-1500L8000,-1500'],
];
check(
  (await sketchLinesAre(anna, 8)) && JSON.stringify(await offsetPaths(anna)) === JSON.stringify(offsetSquares.sort()),
  'drawn anticlockwise it is 500 smaller all round',
);

// Space puts the offset on the other side: a line drawn to the right lies 500 down the screen, not up.
offsetAt = await onPlan(anna, 7500, -2300);
await anna.mouse.click(offsetAt.x, offsetAt.y);
await anna.keyboard.press(' ');
offsetAt = await onPlan(anna, 9000, -2300);
await anna.mouse.click(offsetAt.x, offsetAt.y);
await anna.keyboard.press('Escape');
await hintIs(anna, 'Click to enter line start point.');
check(
  (await sketchLinesAre(anna, 9)) && (await offsetPaths(anna)).includes('M7500,-1800L9000,-1800'),
  'Space puts the offset on the other side',
);

await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.waitForSelector('#sketch-box [data-sketch-box="ask"]');
await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="yes"]');
await anna.waitForFunction(() => S.tool === 'select' && !document.querySelector('#pv-canvas [data-sketch-line]'));
check(
  (await anna.evaluate(() => window.spare.elements.size)) === offsetElements,
  'Cancel and Yes leave sketch mode with nothing made',
);
