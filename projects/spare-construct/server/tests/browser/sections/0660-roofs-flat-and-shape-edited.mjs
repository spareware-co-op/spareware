console.log('\n   Roofs, flat and shape-edited');
// Covers: app/tools/architecture/roof.js app/tools/architecture/roof-shape.js crates/construct-roofs/ crates/construct-api/src/cloud/roofs.rs crates/construct-api/src/cloud/roofs/ crates/construct-regen/src/roofs.rs crates/construct-regen/src/roof_plan.rs
// Anna sketches a flat roof, 3 m by 1.8 m, of the Concrete 200, 100 insulation type (300 mm in all), 300
// mm of overhang on every side; she picks it and puts a point 30 mm down in the middle: an outlet. Both
// plans draw the point with its height and the creases of its four falls (eight lines), and both browsers
// hold the body: every layer follows the top, so it is built down to 31 mm under the outlet (30 mm and the
// square-measured thickness's little more) and up to 300 mm at the corners; the server's rows give its top
// face's highest and lowest points, and no slope area. She lowers one edge by the row of its own; a form
// that rises from an edge is turned back in the server's words (one or the other); she lets go, and only
// then does Ben pick the roof and put a point of his own. Her reset and her undo of it are seen in both
// browsers, and she deletes the roof so the plan ends as it began.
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
  // What stands on Level 1 now, which Ben's page holds only once it shows that plan.
  const rsKnown = await ben.evaluate(() => [...window.spare.elements.keys()]);
  await anna.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:roof"]');
  const rsTypeField = '#pv-side select[data-key="roof-type"]';
  await anna.waitForSelector(`${rsTypeField} option[value="roof-concrete-200-insulated"]`, { state: 'attached' });
  await anna.locator(rsTypeField).selectOption({ label: 'Concrete 200, 100 insulation' });
  await anna.waitForSelector('#pv-side [data-roof-layers="roof-concrete-200-insulated"]');
  await anna.locator('#pv-side select[data-key="roof-form"]').selectOption('flat');
  const rsCorners = [[7000, -2300], [10000, -2300], [10000, -500], [7000, -500]];
  // Each corner clicked with the plan zoomed in about it (a pixel 3 mm or less): on the plan fitted
  // to the level the snaps' reach took corners to what is drawn near them, and the sketch came out
  // smaller than 3 m by 1.8 m.
  for (const corner of [...rsCorners, rsCorners[0]]) await cwClickZoomed(corner);
  await anna.waitForSelector('#pv-side [data-roof-sketch="closed"]');
  await anna.keyboard.press('Enter');
  const rsOf = (known) => [...window.spare.elements.values()].find((p) => p.el.kind === 'roof' && !known.includes(p.el.id))?.el.id;
  await ben.waitForFunction(rsOf, rsKnown);
  const rsId = await ben.evaluate(rsOf, rsKnown);
  check(Boolean(rsId), 'Anna sketches a flat roof, 3 m by 1.8 m with 300 mm of overhang, and Ben has it');
  await anna.keyboard.press('Escape');

  const rsPick = async (page) => {
    await page.waitForSelector(`g.element[data-id="${rsId}"] path.roof`, { state: 'attached' });
    const at = await onPlan(page, 8500, -1400);
    await page.mouse.click(at.x, at.y);
    try {
      await page.waitForSelector('#pv-side [data-roof-top-part]');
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
      console.log(`      pick of ${rsId} at ${at.x},${at.y} found no shape part: ${JSON.stringify(seen)}`);
      throw error;
    }
    await page.waitForFunction((who) => window.spare.claims.get(who)?.person === window.spare.me.person.id, rsId);
  };
  const rsLetGo = async (page) => {
    await page.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
    await ben.waitForFunction((who) => !window.spare.claims.has(who), rsId);
    await anna.waitForFunction((who) => !window.spare.claims.has(who), rsId);
  };
  const rsRead = (id) => ben.evaluate((url) => fetch(url).then((r) => r.json()), `${model}/parameters/${id}`);
  const rsShown = (view, id) => view.parameters.find((p) => p.id === id)?.shown;
  const rsPoints = (id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.map((p) => p.id).join(',');
  const rsBody = ([id, low, high]) => window.spare.elements.get(id)?.shape?.bounds?.min?.[2] === low && window.spare.elements.get(id).shape.bounds.max[2] === high;
  const rsPoint = (id, point) => `[data-roof-top="${id}"] [data-roof-top-point="${point}"]`;

  await rsPick(anna);
  check((await anna.locator('#pv-side [data-roof-top-now]').textContent()) === 'Plain', "Anna's palette says the roof's top is plain");
  await anna.locator('#pv-side input[data-key="roof-top-height"]').fill('-30 mm');
  await anna.locator('#pv-side input[data-key="roof-top-height"]').press('Enter');
  await anna.click('#pv-side [data-key="roof-top-point"]');
  await anna.waitForSelector('#pv-side [data-roof-pick="point"]');
  const rsOutlet = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(rsOutlet.x, rsOutlet.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(rsPoint(rsId, 'p0'), { state: 'attached' });
    await page.waitForFunction(rsBody, [rsId, -31, 300]);
    await page.waitForFunction((id) => document.querySelectorAll(`[data-roof-top="${id}"] line.roof-top-crease`).length === 8, rsId);
    const label = await page.locator(`${rsPoint(rsId, 'p0')} text`).textContent();
    check(label === '-30 mm', `${who}'s plan draws the outlet with its height, ${label}, and its four falls, and holds the body 31 mm under the base at the outlet and 300 mm up at the corners`);
  }
  pass("Anna's outlet lowers the roof's top, and Ben sees the new top");
  const rsRows = await until(
    () => rsRead(rsId),
    (view) => rsShown(view, 'roof.lowest') !== undefined,
    'the server works out the edited roof',
  );
  check(
    rsShown(rsRows, 'roof.highest') === '300 mm' && rsShown(rsRows, 'roof.lowest') === '270 mm' && rsShown(rsRows, 'roof.slope-area') === undefined,
    `the server gives the roof's highest point, ${rsShown(rsRows, 'roof.highest')}, and its lowest, ${rsShown(rsRows, 'roof.lowest')}, and claims no slope area`,
  );
  await anna.waitForFunction(() => document.querySelector('#pv-side [data-read-only="roof.lowest"]')?.textContent === '270 mm');
  await shot(ben, 'ben-roof-outlet');

  // An edge lowered by its own row: every point on it, and a point at each end of it.
  const rsEdge = anna.locator('#pv-side input[data-key^="roof-top-edge-"]').first();
  await rsEdge.fill('-60 mm');
  await rsEdge.press('Enter');
  for (const page of [anna, ben]) await page.waitForFunction((id) => window.spare.elements.get(id)?.el.recipe.args.top?.points?.length === 3, rsId);
  const rsLowest = await until(
    () => rsRead(rsId),
    (view) => rsShown(view, 'roof.lowest') === '240 mm',
    'the server reads the lowered edge',
  );
  check(rsShown(rsLowest, 'roof.highest') === '300 mm', "Anna lowers one edge 60 mm in its row: the server's lowest point is 240 mm, the corners of the others still 300 mm");

  // A form that rises from an edge: refused, in the roof's words, and the roof is as it was.
  await anna.locator('#pv-side select[data-key="roof-own-form"]').selectOption('mono');
  // A panel is not drawn again under the control a person is still in: they click away, and it shows the refusal.
  await anna.evaluate(() => document.activeElement?.blur());
  await anna.waitForSelector('#pv-side [data-problem="roof-edit"]');
  const rsRefusal = await anna.locator('#pv-side [data-problem="roof-edit"]').textContent();
  check(
    /a roof either rises from an edge at a pitch or has its shape edited, not both/.test(rsRefusal) &&
      (await anna.evaluate((id) => window.spare.elements.get(id).el.recipe.args.edges.every((edge) => !edge.pitch), rsId)),
    `a pitch on an edited roof is turned back in the server's words, and the roof is as it was: ${rsRefusal}`,
  );

  // Anna lets go; Ben picks the roof and puts a point of his own, 10 mm down.
  await rsLetGo(anna);
  await rsPick(ben);
  await ben.locator('#pv-side input[data-key="roof-top-height"]').fill('-10 mm');
  await ben.locator('#pv-side input[data-key="roof-top-height"]').press('Enter');
  await ben.click('#pv-side [data-key="roof-top-point"]');
  await ben.waitForSelector('#pv-side [data-roof-pick="point"]');
  const rsBen = await onPlan(ben, 9500, -700);
  await ben.mouse.click(rsBen.x, rsBen.y);
  for (const [who, page] of [['Anna', anna], ['Ben', ben]]) {
    await page.waitForSelector(rsPoint(rsId, 'p3'), { state: 'attached' });
    const label = await page.locator(`${rsPoint(rsId, 'p3')} text`).textContent();
    check(label === '-10 mm', `${who}'s plan draws Ben's point with its height, ${label}`);
  }
  check(
    (await anna.evaluate(rsPoints, rsId)) === 'p0,p1,p2,p3',
    "both people's points are in the roof: Anna's outlet and edge, and Ben's point",
  );
  pass("Ben's point lands on top of Anna's edits once she has let go, and she sees it");
  await rsLetGo(ben);

  // Reset shape, and its undo.
  await rsPick(anna);
  await anna.click('#pv-side [data-key="roof-top-reset"]');
  for (const page of [anna, ben]) {
    await page.waitForFunction((id) => !document.querySelector(`[data-roof-top="${id}"]`) && !window.spare.elements.get(id)?.el.recipe.args.top, rsId);
    await page.waitForFunction(rsBody, [rsId, 0, 300]);
  }
  pass("Anna's reset takes the shape off, and both browsers hold the plain roof's body, 300 mm up from its base");
  await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'roof.shape.reset');
  await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
  for (const page of [anna, ben]) await page.waitForSelector(rsPoint(rsId, 'p0'), { state: 'attached' });
  pass('and her undo puts the shape back, in both browsers');
  await ben.waitForTimeout(1500);
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    const mismatched = await page.evaluate(() => window.spare.mismatches);
    if (mismatched.length) console.log(JSON.stringify(mismatched).slice(0, 3000));
    check(mismatched.length === 0, `every body ${name}'s page built, the shape-edited roof included, matches the server's`);
  }

  // The roof deleted: the plan ends as it began.
  await rsLetGo(anna);
  await rsPick(anna);
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  await ben.waitForFunction((id) => !document.querySelector(`g.element[data-id="${id}"]`), rsId);
  pass('Anna deletes her roof, and it is gone from both plans');

  // A roof that rises from an edge shows no shape controls, not even for the moment before its
  // filling comes: a watcher on the page sees none appear while Anna picks it.
  await anna.evaluate(() => {
    const at = (x, y) => ({ id: `m${x}-${y}`, at: [`${x}`, `${y}`] });
    window.spare.edit('roof.create', {
      element: 'RP-1',
      type: 'roof-concrete-200-insulated',
      level: window.spare.level,
      footprint: { outer: [at(7000, -2300), at(10000, -2300), at(10000, -500), at(7000, -500)] },
      form: 'mono',
      pitch: '1:4',
    });
  });
  await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.elements.has('RP-1'));
  await anna.waitForSelector('g.element[data-id="RP-1"] path.roof', { state: 'attached' });
  await anna.evaluate(() => {
    window.sawRoofTop = false;
    new MutationObserver(() => {
      if (document.querySelector('#pv-side [data-roof-top-part]')) window.sawRoofTop = true;
    }).observe(document.body, { childList: true, subtree: true });
  });
  const rpAt = await onPlan(anna, 8500, -1400);
  await anna.mouse.click(rpAt.x, rpAt.y);
  await anna.waitForSelector('#pv-side [data-roof-top-pitched]');
  check(
    !(await anna.evaluate(() => window.sawRoofTop)) && (await anna.locator('#pv-side [data-roof-top-part]').count()) === 0,
    'a mono-pitch roof shows words in place of the shape controls, and no control appeared while it was picked',
  );
  await anna.waitForFunction(() => !document.activeElement?.closest('input,textarea,select'));
  await anna.keyboard.press('Delete');
  for (const page of [anna, ben]) await page.waitForFunction(() => !window.spare.elements.has('RP-1'));
}


