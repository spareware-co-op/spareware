console.log("\n   A floor's boundary edited in sketch mode");
// Covers: app/tools/architecture/sketch-mode.js app/tools/architecture/floor.js app/tools/architecture/ceiling.js
//   crates/construct-api/src/cloud/sketch_lines.rs crates/construct-api/src/cloud/floors.rs
// As the other program's 2027, read on 12 Dec 2026 (construct-standard 04, F): a chosen floor's tab is
// "Modify | Floors" with Mode: Edit Boundary. Edit Boundary is sketch mode on the floor's own lines,
// the tab "Floors > Edit Boundary", no drawing chosen ("Click to select, TAB for alternates, CTRL
// adds, SHIFT unselects."); a line under the pointer is "<Sketch> : Model Lines". Cancel with
// nothing changed leaves at once, the floor still chosen; a double-click on the floor is Edit
// Boundary too. A line picked and deleted with Delete goes, the floor stays; a line drawn with Line
// ends its chain at the first Esc and leaves the drawing at the second. Finish changes the floor's
// boundary for both browsers, its new side named by the new line. Cancel after a change asks
// "Sketch Edits Discarded": "Quitting cannot be undone. Are you sure you want to discard edits to
// Floor?"; Yes leaves the floor as it was. Her undo takes the change and the floor back.
const ebFloor = 'F-edit-boundary';
const ebLine = (id, from, to) => ({ id, from: from.map(String), to: to.map(String) });
await anna.evaluate(
  ([floor, lines]) =>
    window.spare.edit('floor.create', { element: floor, type: 'floor-concrete-150-screed-50', level: '1', lines }),
  [
    ebFloor,
    [
      ebLine('eb-bottom', [7000, -2300], [10000, -2300]),
      ebLine('eb-right', [10000, -2300], [10000, -500]),
      ebLine('eb-top', [10000, -500], [7000, -500]),
      ebLine('eb-left', [7000, -500], [7000, -2300]),
    ],
  ],
);
for (const page of [anna, ben]) await page.waitForSelector(`g.element[data-id="${ebFloor}"]`, { state: 'attached' });
await anna.waitForFunction(() => window.spare.pending.length === 0);
const ebSides = (id) => window.spare.elements.get(id)?.fill?.recipe?.args?.loops?.[0]?.map((corner) => corner.id).sort() ?? [];
const ebLines = (page) => page.evaluate(() => [...document.querySelectorAll('#pv-canvas [data-sketch-line]')].map((line) => line.dataset.sketchLine).sort());
const ebTab = (page, words) => page.locator('#ribbon [role="tab"]', { hasText: words }).waitFor();

// Chosen, its tab is Floors with Edit Boundary.
let ebAt = await onPlan(anna, 7000, -1400);
await anna.mouse.click(ebAt.x, ebAt.y);
await anna.waitForFunction((id) => S.sel === id, ebFloor);
await ebTab(anna, 'Floors');
check((await anna.locator('#ribbon [data-act="stacksketchedit"]').count()) === 1, "a chosen floor's tab is Floors, with Mode: Edit Boundary");

await anna.click('#ribbon [data-act="stacksketchedit"]');
await ebTab(anna, 'Floors > Edit Boundary');
await hintIs(anna, 'Click to select, TAB for alternates, CTRL adds, SHIFT unselects.');
check(
  JSON.stringify(await ebLines(anna)) === JSON.stringify(['eb-bottom', 'eb-left', 'eb-right', 'eb-top']) &&
    (await anna.locator('#ribbon [data-act="stacksketchdraw"][aria-pressed="true"]').count()) === 0 &&
    (await anna.locator('#ribbon [data-act="stacksketchboundary"]:not([aria-pressed="true"])').count()) === 1 &&
    (await anna.locator('#pv-canvas.sketching').count()) === 1,
  "Edit Boundary is sketch mode on the floor's own four lines, no drawing chosen (Boundary Line off), the model greyed",
);
await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.waitForFunction((id) => S.tool === 'select' && S.sel === id, ebFloor);
check((await anna.locator('#sketch-box').count()) === 0, 'Cancel with nothing changed leaves at once, the floor still chosen');

// A double-click is Edit Boundary too; a line is named, picked and deleted.
ebAt = await onPlan(anna, 7000, -1400);
await anna.mouse.dblclick(ebAt.x, ebAt.y);
await ebTab(anna, 'Floors > Edit Boundary');
const ebOn = await onPlan(anna, 8500, -500);
await anna.mouse.move(ebOn.x, ebOn.y);
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent === '<Sketch> : Model Lines');
await anna.mouse.click(ebOn.x, ebOn.y);
// A level line's box has no height, so it is waited for as there, not as seen.
await anna.waitForSelector('#pv-canvas [data-sketch-line="eb-top"].sketch-chosen', { state: 'attached' });
await anna.keyboard.press('Delete');
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 3);
check(await anna.evaluate((id) => window.spare.elements.has(id), ebFloor), 'a line under the pointer is named, picked, and Delete deletes it and not the floor');

// Line: Esc ends the chain, a second Esc leaves the drawing.
await anna.click('#ribbon [data-act="stacksketchdraw"][data-a="line"]');
await hintIs(anna, 'Click to enter line start point.');
await floorClicks(anna, [[10000, -500], [7000, -500]]);
await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 4);
await hintIs(anna, 'Enter line end point.');
await anna.keyboard.press('Escape');
await hintIs(anna, 'Click to enter line start point.');
await anna.keyboard.press('Escape');
await hintIs(anna, 'Click to select, TAB for alternates, CTRL adds, SHIFT unselects.');
check((await anna.locator('#ribbon [role="tab"]', { hasText: 'Floors > Edit Boundary' }).count()) === 1, 'Esc ends the chain, a second leaves the drawing, and neither leaves sketch mode');
const ebNew = (await ebLines(anna)).find((id) => !id.startsWith('eb-'));
await anna.click('#ribbon [data-act="stacksketchfinish"]');
await anna.waitForFunction((id) => S.tool === 'select' && S.sel === id, ebFloor);
await ben.waitForFunction(([id, side]) => window.spare.elements.get(id)?.fill?.recipe?.args?.loops?.[0]?.some((corner) => corner.id === side), [ebFloor, ebNew]);
check(
  JSON.stringify(await ben.evaluate(ebSides, ebFloor)) === JSON.stringify(['eb-bottom', 'eb-left', 'eb-right', ebNew].sort()),
  "Finish changes the floor's boundary for both browsers, its new side named by the new line",
);

// Cancel after a change asks first.
await anna.click('#ribbon [data-act="stacksketchedit"]');
await ebTab(anna, 'Floors > Edit Boundary');
const ebLeft = await onPlan(anna, 7000, -1400);
await anna.mouse.click(ebLeft.x, ebLeft.y);
await anna.waitForSelector('#pv-canvas [data-sketch-line="eb-left"].sketch-chosen', { state: 'attached' });
await anna.keyboard.press('Delete');
await anna.click('#ribbon [data-act="stacksketchcancel"]');
await anna.waitForSelector('#sketch-box [data-sketch-box="ask"]');
const ebAsk = await anna.locator('#sketch-box').textContent();
check(
  ebAsk.includes('Sketch Edits Discarded') && ebAsk.includes('Quitting cannot be undone. Are you sure you want to discard edits to Floor?'),
  'Cancel after a change asks "Sketch Edits Discarded", in the other program\'s words',
);
await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="yes"]');
await anna.waitForFunction((id) => S.tool === 'select' && S.sel === id, ebFloor);
check(JSON.stringify(await anna.evaluate(ebSides, ebFloor)) === JSON.stringify(['eb-bottom', 'eb-left', 'eb-right', ebNew].sort()), 'Yes leaves the floor as it was');

// Her undo: the boundary, then the floor.
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.boundary' && window.spare.pending.length === 0);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await ben.waitForFunction(([id, side]) => window.spare.elements.get(id)?.fill?.recipe?.args?.loops?.[0]?.some((corner) => corner.id === side), [ebFloor, 'eb-top']);
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'floor.create' && window.spare.pending.length === 0);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
for (const page of [anna, ben]) await page.waitForFunction((id) => !window.spare.elements.has(id) && window.spare.pending.length === 0, ebFloor);
pass('her undo takes the new boundary and then the floor away, in both browsers');
