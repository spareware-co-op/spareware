console.log('\n   Ceilings, shape-edited');
// Covers: app/tools/architecture/ceiling.js app/tools/architecture/sketch-mode.js crates/construct-api/src/cloud/sketch_lines.rs app/tools/architecture/ceiling-shape.js app/tools/architecture/slab-shape.js crates/construct-slabs/ crates/construct-api/src/cloud/ceilings.rs crates/construct-api/src/cloud/ceilings/
// As the other program's 2027 (construct-standard 04, "Ceiling", read on 12 Dec 2026): the ceiling tool
// starts with Automatic Ceiling chosen ("Click in an area bounded by walls to create ceiling"); Sketch
// Ceiling opens sketch mode, its tab Create Ceiling Boundary with Line chosen and Auto Ceiling there
// until a line is drawn; Cancel then asks to discard Ceiling, and No keeps the sketch.
// Anna sketches a plain ceiling, 3 m by 1.8 m, of the first ceiling type, 2600 mm over its level (the default), picks
// it, and puts a point 100 mm up in the middle: a dome. Both plans draw the point with its height and the
// creases the server's triangles make (four falls, so eight lines), and both browsers hold the body as it
// was built: every layer follows the top, the 13 mm plaster measured square to its falls, so the box goes
// out to 14 mm under the corners and up to 100 mm at the dome; the server's rows give the exposed face's
// highest point. She raises one edge by the row of its own in the palette (the point on each end of it is
// made), draws a split line and sets its height in its row, and a point put off the ceiling is turned
// back in the server's words. She lets go; only then does Ben pick the ceiling and lower a point of his
// own, and both records hold both people's points. Her reset takes the shape off and her undo puts it
// back, each seen in both browsers; she deletes the ceiling so the plan ends as it began.
{
  // The plan of Level 1, where the seed building's wall W-101 stands (an earlier section deletes its door D-101); the section before this one left Level 2's open.
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.click('#b-disc');
    await page.click('#disc-menu [data-a="architecture"]');
    await page.waitForSelector('#browser [data-act="view"][data-a="l1"]');
    await page.click('#browser [data-act="view"][data-a="l1"]');
    try {
      await page.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(() => ({
        elements: [...document.querySelectorAll('#pv-canvas g.element')].map((g) => g.dataset.id).slice(0, 12),
        browser: document.querySelector('#browser')?.innerText.slice(0, 200),
        side: document.querySelector('#pv-side')?.innerText.slice(0, 120),
      }));
      console.log(`      ${who}'s page shows no wall W-101 on Level 1: ${JSON.stringify(seen)}`);
      throw error;
    }
  }
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  // The detail section's floor F-dt, with its slope, is left standing where this section draws: Anna
  // deletes it first, so nothing of hers is under the ceiling.
  if (await anna.evaluate(() => window.spare.elements.has('F-dt'))) {
    await anna.evaluate(() => window.spare.edit('element.delete', { element: 'F-dt' }));
    for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('F-dt'));
    await anna.waitForFunction(() => window.spare.pending.length === 0);
    await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  }
  // What stands on Level 1 now, which Ben's page holds only once it shows that plan.
  const csKnown = await ben.evaluate(() => [...window.spare.elements.keys()]);
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:ceiling"]');
  await hintIs(anna, 'Click in an area bounded by walls to create ceiling');
  check(
    (await anna.locator('#ribbon [data-act="stackceilingmode"][data-a="room"][aria-pressed="true"]').count()) === 1 &&
      (await anna.locator('#ribbon [data-act="stackceilingmode"][data-a="sketch"][aria-pressed="false"]').count()) === 1,
    'the ceiling tool starts with Automatic Ceiling chosen and Sketch Ceiling beside it',
  );
  await anna.click('#ribbon [data-act="stackceilingmode"][data-a="sketch"]');
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Create Ceiling Boundary' }).waitFor();
  await hintIs(anna, 'Click to enter line start point.');
  check(
    (await anna.locator('#ribbon [data-act="stacksketchdraw"][data-a="line"][aria-pressed="true"]').count()) === 1 &&
      (await anna.locator('#ribbon [data-act="stackceilingmode"][data-a="room"]').count()) === 1,
    'Sketch Ceiling opens sketch mode: Create Ceiling Boundary, Line chosen, Auto Ceiling there while nothing is drawn',
  );
  const csCorners = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
  await floorClicks(anna, csCorners.slice(0, 2));
  await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 1);
  check(
    (await anna.locator('#ribbon [data-act="stackceilingmode"]').count()) === 0 &&
      (await anna.locator('#ribbon button[aria-disabled="true"]', { hasText: 'Auto Ceiling' }).count()) === 1,
    'Auto Ceiling is greyed once a line is drawn',
  );
  await anna.click('#ribbon [data-act="stacksketchcancel"]');
  await anna.waitForFunction(() => /Are you sure you want to discard Ceiling\?/.test(document.querySelector('#sketch-box')?.textContent ?? ''));
  await anna.click('#sketch-box [data-act="stacksketchdiscard"][data-a="no"]');
  await sketchLoops(anna, []);
  await floorClicks(anna, [...csCorners.slice(1), csCorners[0]]);
  await anna.waitForFunction(() => document.querySelectorAll('#pv-canvas [data-sketch-line]').length === 4);
  pass('Cancel with a line drawn asks to discard Ceiling, and No keeps the sketch to finish');
  await finishSketch(anna);
  const csOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'ceiling' && !known.includes(p.el.id))?.el.id;
  await ben.waitForFunction(csOf, csKnown);
  const csId = await ben.evaluate(csOf, csKnown);
  check(Boolean(csId), 'Anna sketches a plain ceiling, 3 m by 1.8 m, and Ben has it');
  await anna.keyboard.press('Escape');

  // A page draws a ceiling once it has fetched it: wait for its plan to show it, then click its edge,
  // which is what picks it (its fill takes no click).
  const csPick = async (page, x, y) => {
    await page.waitForSelector(`g.element[data-id="${csId}"] path.ceiling`, { state: 'attached' });
    const at = await onPlan(page, x, y);
    await page.mouse.click(at.x, at.y);
    try {
      await page.waitForSelector('#pv-side [data-ceiling-top-part]');
    } catch (error) {
      // Say what the page showed instead (diagnostics only).
      const seen = await page.evaluate(
        ([px, py]) => {
          const hit = document.elementFromPoint(px, py);
          return {
            under: hit ? `${hit.tagName}.${hit.getAttribute('class') ?? ''} in ${hit.closest('[data-id]')?.dataset.id ?? 'nothing'}` : 'nothing',
            side: document.querySelector('#pv-side')?.innerText.slice(0, 300),
          };
        },
        [at.x, at.y],
      );
      console.log(`      pick of ${csId} at ${at.x},${at.y} found no shape part: ${JSON.stringify(seen)}`);
      throw error;
    }
    await page.waitForFunction((who) => window.spare.claims.get(who)?.person === window.spare.me.person.id, csId);
  };
  const csLetGo = async (page) => {
    await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
    await ben.waitForFunction((who) => !window.spare.claims.has(who), csId);
    await anna.waitForFunction((who) => !window.spare.claims.has(who), csId);
  };
  const csRead = (id) => ben.evaluate((url) => fetch(url).then((r) => r.json()), `${model}/parameters/${id}`);
  const csShown = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
  const csPoints = (id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.map((p) => p.id).join(',');
  const csBody = ([id, low, high]) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === low && window.spare.elements.get(id).shape.bounds.max[2] === high;
  const csPoint = (id, point) => `[data-ceiling-top="${id}"] [data-ceiling-top-point="${point}"]`;

  await csPick(anna, 7000, -1400);
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Ceilings' }).waitFor();
  check((await anna.locator('#ribbon [data-act="stacksketchedit"]').count()) === 1, "a chosen ceiling's tab is Ceilings, with Mode: Edit Boundary");
  check(
    (await anna.locator('#pv-side input[aria-label="Height Offset From Level"]').inputValue()) === '2600 mm',
    'the sketched ceiling stands 2600 mm over its level, the default, as the other program',
  );
  check((await anna.locator('#pv-side [data-ceiling-top-now]').textContent()) === 'Plain', "Anna's palette says the ceiling's top is plain");
  await anna.locator('#pv-side input[data-key="ceiling-top-height"]').fill('100 mm');
  await anna.locator('#pv-side input[data-key="ceiling-top-height"]').press('Enter');
  await anna.click('#pv-side [data-key="ceiling-top-point"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csDome = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(csDome.x, csDome.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(csPoint(csId, 'p0'), { state: 'attached' });
    await page.waitForFunction(csBody, [csId, -14, 100]);
    await page.waitForFunction((id) => document.querySelectorAll(`[data-ceiling-top="${id}"] line.ceiling-top-crease`).length === 8, csId);
    const label = await page.locator(`${csPoint(csId, 'p0')} text`).textContent();
    check(label === '100 mm', `${who}'s plan draws the dome with its height, ${label}, and its four falls, and holds the body 14 mm under its corners and 100 mm up at the dome`);
  }
  pass("Anna's dome raises the ceiling's top, and Ben sees the new top");
  const csDomeRows = await until(
    () => csRead(csId),
    (view) => csShown(view, 'ceiling.highest') !== undefined,
    'the server works out the edited ceiling',
  );
  check(
    csShown(csDomeRows, 'ceiling.highest') === '100 mm' && csShown(csDomeRows, 'ceiling.area') === '5.40 m²',
    `the server gives the dome's highest point, ${csShown(csDomeRows, 'ceiling.highest')}, and its area, ${csShown(csDomeRows, 'ceiling.area')}`,
  );
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="ceiling.highest"]')?.textContent === '100 mm');
  check(
    (await anna.locator('#pv-side [data-ceiling-top-now]').textContent()) === '1 point, 0 split lines',
    "Anna's palette lists the point, read from the record",
  );
  await shot(ben, 'ben-ceiling-dome');

  // An edge raised by its own row: every point on it, and a point at each end of it.
  const csEdge = anna.locator('#pv-side input[data-key^="ceiling-top-edge-"]').first();
  await csEdge.fill('60 mm');
  await csEdge.press('Enter');
  for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 3, csId);
  check(
    (await ben.evaluate(csPoints, csId)) === 'p0,p1,p2' &&
      (await ben.evaluate((id) => window.spare.elements.get(id).el.recipe.args.top.points.filter((p) => p.height === `length:q0:${60 * 6400}`).length, csId)) === 2,
    "Anna raises one edge 60 mm in its row: both browsers' records hold a point at each end of it, 60 mm up",
  );
  for (const page of [anna, ben]) await page.waitForFunction(csBody, [csId, -14, 100]);

  // A split line by two clicks, on the two long sides, and its height in its row: both its ends.
  await anna.click('#pv-side [data-key="ceiling-top-split"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="split"]');
  const csFrom = await onPlan(anna, 7000, -1000);
  await anna.mouse.click(csFrom.x, csFrom.y);
  await anna.waitForSelector('#pv-side [data-ceiling-pick="split-end"]');
  const csTo = await onPlan(anna, 10000, -1000);
  await anna.mouse.click(csTo.x, csTo.y);
  for (const page of [anna, ben]) await page.waitForSelector(`[data-ceiling-top="${csId}"] [data-ceiling-top-split="s0"]`, { state: 'attached' });
  const csLine = anna.locator('#pv-side input[data-key="ceiling-top-line-s0"]');
  await csLine.fill('50 mm');
  await csLine.press('Enter');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.filter((p) => p.height === `length:q0:${50 * 6400}`).length === 2, csId);
  }
  pass("Anna draws a split line and sets its height in its row: both ends are 50 mm, in both browsers");

  // A point off the ceiling: turned back in the server's words, nothing changed.
  await anna.click('#pv-side [data-key="ceiling-top-point"]');
  await anna.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csOff = await onPlan(anna, 12000, -1400);
  await anna.mouse.click(csOff.x, csOff.y);
  await anna.waitForSelector('#pv-side [data-problem="ceiling-top"]');
  const csRefusal = await anna.locator('#pv-side [data-problem="ceiling-top"]').textContent();
  check(
    csRefusal === `${csId}'s shape: point p5 is not on the ceiling: it is outside it or in a hole`,
    `a point off the ceiling is turned back in the server's words: ${csRefusal}`,
  );

  // Anna lets go; Ben picks the ceiling and puts a point of his own, 30 mm down.
  await csLetGo(anna);
  await csPick(ben, 7000, -1400);
  await ben.locator('#pv-side input[data-key="ceiling-top-height"]').fill('-30 mm');
  await ben.locator('#pv-side input[data-key="ceiling-top-height"]').press('Enter');
  await ben.click('#pv-side [data-key="ceiling-top-point"]');
  await ben.waitForSelector('#pv-side [data-ceiling-pick="point"]');
  const csBen = await onPlan(ben, 9500, -700);
  await ben.mouse.click(csBen.x, csBen.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(csPoint(csId, 'p5'), { state: 'attached' });
    const label = await page.locator(`${csPoint(csId, 'p5')} text`).textContent();
    check(label === '-30 mm', `${who}'s plan draws Ben's point with its height, ${label}`);
  }
  check(
    (await anna.evaluate(csPoints, csId)) === 'p0,p1,p2,p3,p4,p5',
    "both people's points are in the ceiling: Anna's dome, edge and line, and Ben's point",
  );
  pass("Ben's point lands on top of Anna's edits once she has let go, and she sees it");
  await csLetGo(ben);

  // Reset shape, and its undo.
  await csPick(anna, 7000, -1400);
  await anna.click('#pv-side [data-key="ceiling-top-reset"]');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => !document.querySelector(`[data-ceiling-top="${id}"]`) && !window.spare.elements.get(id)?.el.recipe.args.top, csId);
    await page.waitForFunction(csBody, [csId, -13, 0]);
  }
  pass("Anna's reset takes the shape off, and both browsers hold the plain ceiling's body, 13 mm deep");
  await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'ceiling.shape.reset');
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  for (const page of [anna, ben]) await page.waitForSelector(csPoint(csId, 'p0'), { state: 'attached' });
  pass('and her undo puts the shape back, in both browsers');
  await ben.waitForTimeout(1500);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const mismatched = await page.evaluate(() => window.spare.mismatches);
    if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
    check(mismatched.length === 0, `every body ${name}'s page built, the shape-edited ceiling included, matches the server's`);
  }

  // The ceiling deleted: the plan ends as it began.
  await csLetGo(anna);
  await csPick(anna, 7000, -1400);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), csId);
  pass('Anna deletes her ceiling, and it is gone from both plans');

  // A hole's edges are listed with the outline's and raised the same way: a second ceiling with an
  // opening has eight rows, and the last (an edge of the opening) puts a point at each end of it.
  await anna.evaluate(() => {
    const at = (x, y) => ({ at: [`${x}`, `${y}`] });
    window.spare.edit('ceiling.create', {
      element: 'CH-1',
      type: 'ceiling-plaster-13',
      level: window.spare.level,
      offset: '2700 mm',
      boundary: {
        outer: [at(7000, -2300), at(10000, -2300), at(10000, -500), at(7000, -500)],
        holes: [[at(7500, -2000), at(8000, -2000), at(8000, -1600), at(7500, -1600)]],
      },
    });
  });
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('CH-1'));
  await ben.waitForFunction(() => window.spare.elements.has('CH-1'));
  for (const page of [anna, ben]) await page.waitForSelector('g.element[data-id="CH-1"] path.ceiling', { state: 'attached' });
  await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
  const chAt = await onPlan(anna, 7000, -1400);
  await anna.mouse.click(chAt.x, chAt.y);
  await anna.waitForSelector('#pv-side [data-ceiling-top-part]');
  await anna.waitForFunction(() => document.querySelectorAll('#pv-side input[data-key^="ceiling-top-edge-"]').length === 8);
  const chHole = anna.locator('#pv-side input[data-key^="ceiling-top-edge-"]').last();
  await chHole.fill('40 mm');
  await chHole.press('Enter');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 2, 'CH-1');
  }
  pass("a ceiling with an opening lists the opening's four edges with the outline's four, and the last row raises an edge of the opening: a point at each end, in both browsers");
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('CH-1'));
  pass('Anna deletes the ceiling with an opening, and it is gone from both pages');
}

