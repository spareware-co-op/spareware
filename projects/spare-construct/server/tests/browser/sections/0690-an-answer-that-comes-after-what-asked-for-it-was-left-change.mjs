console.log('\n   An answer that comes after what asked for it was left changes nothing');
// Covers: app/core/state.js app/core/open.js app/core/hub.js app/core/browser.js app/core/channel.js
//  app/core/shapes.js app/core/dialogs.js app/core/parameters.js app/tools/architecture/wall.js app/tools/architecture/ceiling.js
//  app/tools/architecture/curtain.js app/tools/architecture/floor.js app/tools/architecture/roof.js
//  app/tools/architecture/grid.js app/tools/workshop/elements.js app/tools/architecture/family.js
//  app/tools/architecture/area.js app/tools/architecture/room.js app/tools/architecture/railing.js
//  app/tools/architecture/column.js app/tools/architecture/stair.js app/tools/project/levels.js
{
// Each answer here is held on the page's side (fetched from the server, then kept back), the person
// moves on before it comes (opens a package, another model, another hub), and only then is it let
// through. A page counts an answer (spare.asking) before the code that asked for it goes on, so each
// check reads what the page holds once that code has done what it does with it there and then: none
// waits a fixed time. What a late answer must not do is checked, not waited for: kept, drawn, said
// or read on from.
const laHold = async (page, url, method = 'GET') => {
  let asked = 0;
  let last = null;
  let open = false;
  const gates = []; // each read held, in the order the page asked for it: what lets it through
  const waiting = []; // each wait for the page to have asked so many times
  const hold = async (route) => {
    if (route.request().method() !== method) return route.fallback();
    asked += 1;
    last = new URL(route.request().url()).pathname.split('/').slice(-2).join('/'); // as spare.asking names it
    let letThrough = () => {};
    const gate = new Promise((done) => {
      letThrough = done;
    });
    gates.push(letThrough);
    if (open) letThrough();
    for (const wait of waiting) if (asked >= wait.n) wait.done();
    try {
      const response = await route.fetch();
      await gate;
      await route.fulfill({ response });
    } catch {
      // the page was closed while it was held
    }
  };
  await page.route(url, hold);
  const release = () => {
    open = true;
    for (const letThrough of gates) letThrough();
  };
  return {
    asked: () => asked,
    path: () => last,
    // Once the page has asked `n` times (each of those reads held); it fails, saying `what`, when the
    // page has not within the 15 s a page is given here to show what it should.
    whenAsked: (n, what) =>
      new Promise((done, fail) => {
        if (asked >= n) return done();
        const late = setTimeout(() => fail(new Error(`FAILED: ${what} (asked ${asked} times)`)), 15000);
        waiting.push({
          n,
          done: () => {
            clearTimeout(late);
            done();
          },
        });
      }),
    // Lets the `n`th read through (the first is 1), the others still held.
    letThrough: (n) => gates[n - 1](),
    release,
    drop: async () => {
      release();
      await page.unroute(url, hold);
    },
  };
};
const laAnswers =(page, path) => page.evaluate((p) => window.spare.asking.filter((a) => a.path === p).length, path);
const laAnswered = (page, path, before, count = 1) =>
  page.waitForFunction(([p, n]) => window.spare.asking.filter((a) => a.path === p).length >= n, [path, before + count], { timeout: 15000 });
// The same, holding only the first read of `url` and answering it as `answer` says: `{ status }` fails
// it, `{ json }` changes what it says (so that an answer that must not be taken shows if it is); later
// reads go through as they are.
const laHoldFirst = async (page, url, answer) => {
  let asked = 0;
  let open = () => {};
  const gate = new Promise((done) => {
    open = done;
  });
  const hold = async (route) => {
    if (route.request().method() !== 'GET') return route.fallback();
    asked += 1;
    if (asked > 1) return route.fallback();
    try {
      const response = await route.fetch();
      // A changed answer is sent without the server's headers: its length is not theirs.
      const json = answer.json ? answer.json(await response.json()) : undefined;
      await gate;
      if (answer.status) await route.fulfill({ status: answer.status, json: { error: 'Held, then failed.' } });
      else if (answer.json) await route.fulfill({ status: response.status(), json });
      else await route.fulfill({ response });
    } catch {
      // the page was closed while it was held
    }
  };
  await page.route(url, hold);
  return {
    asked: () => asked,
    release: () => open(),
    drop: async () => {
      open();
      await page.unroute(url, hold);
    },
  };
};
// Every read a page asks for, in order, as it asks: what a late answer goes on to read shows here
// at once, where its answer would come only later.
const laWatchReads = (page) =>
  page.evaluate(() => {
    const c = window.spare;
    if (c.readsAsked) return;
    c.readsAsked = [];
    const fetchBefore = window.fetch;
    window.fetch = (path, options) => {
      c.readsAsked.push(String(path));
      return fetchBefore(path, options);
    };
  });
const laReadsNow = (page) => page.evaluate(() => window.spare.readsAsked.length);
const laReadsOf = (page, from, model) =>
  page.evaluate(([n, m]) => window.spare.readsAsked.slice(n).filter((path) => path.includes(`/models/${m}/`)), [from, model]);
// Whether `key` (a kept read's) names the opening open now: core/state.js's openKey.
const laOfOpen = (page, name) =>
  page.evaluate((k) => {
    const c = window.spare;
    const key = k.split('.').reduce((at, part) => at?.[part], c);
    return typeof key === 'string' && key.startsWith(`${c.project}/${c.model?.id ?? ''}/${c.opening}/`);
  }, name);
// Whether a kept read's key, once it has come, names `model` (whichever opening it was read in).
const laNamesModel = (page, name, model) =>
  page
    .waitForFunction(
      ([k, m]) => {
        const key = k.split('.').reduce((at, part) => at?.[part], window.spare);
        return typeof key === 'string' && key.split('/').includes(m);
      },
      [name, model],
      { timeout: 15000 },
    )
    .then(() => true, () => false);
const laHasOpen = (page, name) =>
  page
    .waitForFunction(
      (k) => {
        const c = window.spare;
        const key = k.split('.').reduce((at, part) => at?.[part], c);
        return typeof key === 'string' && key.startsWith(`${c.project}/${c.model?.id ?? ''}/${c.opening}/`);
      },
      name,
      { timeout: 15000 },
    )
    .then(() => true, () => false);
const laToast = (page) => page.evaluate(() => document.getElementById('toast-m')?.textContent ?? '');
const laClick = async (page, x, y) => {
  const at = await page.evaluate(([mx, my]) => {
    const svg = document.querySelector('#pv-canvas svg');
    const point = svg.createSVGPoint();
    point.x = mx;
    point.y = my;
    const screen = point.matrixTransform(svg.getScreenCTM());
    return { x: screen.x, y: screen.y };
  }, [x, y]);
  // Where a person would click: once nothing (a toast, a note) covers that spot of the plan.
  await page.waitForFunction(([px, py]) => document.elementFromPoint(px, py)?.closest('#pv-canvas svg'), [at.x, at.y]);
  await page.mouse.click(at.x, at.y);
};
// A package open to the end: no model, and its file in (Workshop's state says so once it is).
const laOpenPackage = async (page) => {
  await page.locator('[data-act="stackpackage"]').first().click();
  await page.waitForFunction(() => window.spare.model === null && window.spare.workshop.state().fixed, null, { timeout: 15000 });
};
const laOpened = (page, id) =>
  page.waitForFunction(
    (model) => window.spare.model?.id === model && window.spare.warnings !== null && window.spare.warningsSettled(),
    id,
    { timeout: 25000 },
  );
const laOpenModel = async (page, id) => {
  await page.locator(`[data-act="stackmodel"][data-model="${id}"]`).click();
  await laOpened(page, id);
};
const laAgree = (page) =>
  page.evaluate(async () => {
    const c = window.spare;
    const server = await fetch(`/api/projects/${c.project}/models/${c.model.id}/warnings`).then((r) => r.json());
    const ids = (list) => JSON.stringify((list ?? []).map((w) => w.identity));
    return ids(server.warnings) === ids(c.warnings);
  });

// 1. A link Anna adds to the Interiors model, its answer held, and a package opened before it comes:
// the link is the server's, and the page neither reads the model's links for it nor says anything
// (core/browser.js, the added link's own check that the model is still open).
await laOpenModel(anna, 'interiors-model');
await laWatchReads(anna);
const laPost = await laHold(anna, '**/models/interiors-model/links', 'POST');
try {
  await anna.locator('#pal-browser [data-act="stacklink"]').first().click();
  await anna.locator('#dlg-b li', { hasText: 'Shared' }).first().locator('[data-act="stackpick"]').click();
  await until(async () => laPost.asked(), (n) => n >= 1, 'the link Anna adds to the Interiors model is on its way');
  await laOpenPackage(anna);
  const toast = await laToast(anna);
  const reads = await laReadsNow(anna);
  const answers = await laAnswers(anna, 'interiors-model/links');
  laPost.release();
  await laAnswered(anna, 'interiors-model/links', answers);
  const said = await laToast(anna);
  check(said === toast, `the added link's answer comes once a package is open, and the page says nothing of it (it says "${said}")`);
  const more = await laReadsOf(anna, reads, 'interiors-model');
  check(more.length === 0, `nor reads anything of the Interiors model for it (${more.join(' ')})`);
  const held = await anna.evaluate(() => ({ links: window.spare.links.length, linked: window.spare.linked.size, fixed: window.spare.fixed.size }));
  check(held.links === 0 && held.linked === 0 && held.fixed === 0, `and holds none of its links (${JSON.stringify(held)})`);
} finally {
  await laPost.drop();
}

// 2. A package opened, its file held, and the Arch model opened before the file comes: the model
// opens to the end, and the file, when it comes, changes nothing (core/open.js, openPackage). The
// package is one the Arch model does not link: holding every package's file would hold the Arch
// model's own linked files too, and its opening would wait at its links, short of its warnings, as
// it would on a network that slow.
await laOpenModel(anna, 'arch-model');
const laLinked = await anna.evaluate(() =>
  window.spare.links.filter((link) => link.kind !== 'live').map((link) => `${link.team}/${link.kind}/${link.package}`),
);
const laListed = await anna
  .locator('[data-act="stackpackage"]')
  .evaluateAll((buttons) => buttons.filter((b) => b.offsetParent !== null).map((b) => ({ id: b.dataset.a, team: b.dataset.team, folder: b.dataset.folder })));
const laPackage = laListed.find((p) => !laLinked.includes(`${p.team}/${p.folder}/${p.id}`));
check(Boolean(laPackage), `a package the Arch model does not link is listed (${laListed.map((p) => p.id).join(' ')}; it links ${laLinked.join(' ')})`);
const laFile = await laHold(anna, `**/teams/${laPackage.team}/folders/${laPackage.folder}/packages/${laPackage.id}/file`);
try {
  await anna
    .locator(`[data-act="stackpackage"][data-a="${laPackage.id}"][data-team="${laPackage.team}"][data-folder="${laPackage.folder}"]`)
    .click();
  await until(async () => laFile.asked(), (n) => n >= 1, `the file of ${laPackage.id} is on its way`);
  check(await anna.evaluate(() => window.spare.model === null), `${laPackage.id} is opening: the page holds no model`);
  await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
  const opened = await laOpened(anna, 'arch-model').then(() => true, () => false);
  check(opened, "the Arch model, opened before the package's file came, opens to the end and reads its warnings");
  check(await laAgree(anna), "and Anna's list of its warnings is the server's");
  check(laFile.asked() === 1, "while the package's file is still held");
  const toast = await laToast(anna);
  const answers = await laAnswers(anna, `${laPackage.id}/file`);
  laFile.release();
  await laAnswered(anna, `${laPackage.id}/file`, answers);
  const now = await anna.evaluate(() => ({
    model: window.spare.model?.id,
    readOnly: window.spare.readOnly,
    packaged: [...window.spare.elements.values()].filter((piece) => piece.seq === 0).map((piece) => piece.el.id),
  }));
  check(now.model === 'arch-model' && !now.readOnly, 'when the file comes, the Arch model is still the one open, open to change');
  check(now.packaged.length === 0, `nothing of the package is put among its pieces (${now.packaged.join(' ')})`);
  const said = await laToast(anna);
  check(said === toast, `and the page says nothing of a fixed version (it says "${said}")`);
} finally {
  await laFile.drop();
}

// 3. A page of Anna's own, loaded now, so that it has read no tool's types and no catalog yet.
const la = await signIn('anna');
await la.click('#b-disc');
await la.click('#disc-menu [data-a="architecture"]');
await la.click('#browser [data-act="view"][data-a="l1"]');
await la.waitForSelector('#pv-canvas g.element[data-id="W-101"]');
await laWatchReads(la);

// 3a. The Types dialog's read of the model's catalog, held; the dialog closed and a package opened
// before it comes: the catalog is not kept, and nothing more is read for the dialog (core/dialogs.js).
await la.evaluate(() => select('W-101'));
await la.waitForFunction(() => window.spare.params?.view.element === 'W-101', null, { timeout: 15000 });
const laCategory = await la.evaluate(() => window.spare.params.view.category?.id ?? null);
check(laCategory !== null, 'the selected wall W-101 has a category');
await la.waitForFunction((id) => window.spare.typeList?.view.category?.id === id, laCategory, { timeout: 15000 });
check(await la.evaluate(() => window.spare.catalog === null), "the page has not read the Arch model's catalog");
const laCatalog = await laHold(la, '**/models/arch-model/catalog');
try {
  await la.locator('#pv-side [data-act="stacktypes"]').first().click();
  await until(async () => laCatalog.asked(), (n) => n >= 1, "the Types dialog asks for the Arch model's catalog");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await laOpenPackage(la);
  const reads = await laReadsNow(la);
  const answers = await laAnswers(la, 'arch-model/catalog');
  laCatalog.release();
  await laAnswered(la, 'arch-model/catalog', answers);
  check(await la.evaluate(() => window.spare.catalog === null), 'the catalog that comes once a package is open is not kept');
  const more = await laReadsOf(la, reads, 'arch-model');
  check(more.length === 0, `and nothing more is read of the Arch model for the dialog (${more.join(' ')})`);
} finally {
  await laCatalog.drop();
}

// 3a2. The same read held again, the dialog closed and the model kept open: the catalog that comes is
// kept, as the open model's, and the closed dialog reads nothing more for itself (core/dialogs.js).
await laOpenModel(la, 'arch-model');
await la.evaluate(() => select('W-101'));
await la.waitForFunction((id) => window.spare.params?.view.element === 'W-101' && window.spare.typeList?.view.category?.id === id, laCategory, {
  timeout: 15000,
});
const laCatalogKept = await laHold(la, '**/models/arch-model/catalog');
try {
  await la.locator('#pv-side [data-act="stacktypes"]').first().click();
  await until(async () => laCatalogKept.asked(), (n) => n >= 1, "the Types dialog asks for the Arch model's catalog again");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  const reads = await laReadsNow(la);
  const answers = await laAnswers(la, 'arch-model/catalog');
  laCatalogKept.release();
  await laAnswered(la, 'arch-model/catalog', answers);
  check(await la.evaluate(() => window.spare.catalog?.model === 'arch-model'), "the catalog that comes once the dialog is closed is kept, as the open model's");
  const more = (await laReadsOf(la, reads, 'arch-model')).filter((path) => path.includes('/types'));
  check(more.length === 0, `and the closed dialog reads no types for itself (${more.join(' ')})`);
} finally {
  await laCatalogKept.drop();
}

// 3a3. The Levels dialog's read of the Arch model's levels, held; the dialog closed and the Interiors
// model opened, whose own Levels dialog reads its levels first; then the Arch model's come: the levels
// the page knows (what the properties palette and the header name a level by) stay the Interiors
// model's (core/dialogs.js).
const laLevels = await laHold(la, '**/models/arch-model/levels');
try {
  await la.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await la.locator('#ribbon [data-act="stacklevels"]').click();
  await until(async () => laLevels.asked(), (n) => n >= 1, "the Levels dialog asks for the Arch model's levels");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await laOpenModel(la, 'interiors-model');
  await la.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await la.locator('#ribbon [data-act="stacklevels"]').click();
  const first = await laNamesModel(la, 'levelList.key', 'interiors-model');
  check(first, "the Interiors model's Levels dialog reads its levels, and the page knows them");
  await la.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  const answers = await laAnswers(la, 'arch-model/levels');
  const held = laLevels.asked();
  laLevels.release();
  await laAnswered(la, 'arch-model/levels', answers, held);
  const known = (await la.evaluate(() => window.spare.levelList?.key ?? null))?.split('/') ?? [];
  check(
    known.includes('interiors-model') && !known.includes('arch-model'),
    `the Arch model's levels come once the Interiors model's are known, and the levels the page knows stay the Interiors model's (${known.join('/')})`,
  );
} finally {
  await laLevels.drop();
}

// 3b. Back on the Arch model after other things were open: what the page had read of it (the selected
// wall's parameters, its category's types, the wall types) is read again, not left waiting on a read
// long over (core/state.js: a read is kept under a key that names the opening it was asked in).
await laOpenModel(la, 'arch-model');
await la.evaluate(() => select('W-101'));
const laParamsAgain = await la
  .waitForFunction(() => window.spare.params?.view.element === 'W-101', null, { timeout: 15000 })
  .then(() => true, () => false);
check(laParamsAgain, "back on the Arch model, the selected wall's parameters are read again and shown");
const laTypeListAgain = await la
  .waitForFunction((id) => window.spare.typeList?.view.category?.id === id, laCategory, { timeout: 15000 })
  .then(() => true, () => false);
check(laTypeListAgain, "and so are its category's types");
await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await la.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:wall"]');
await wallTopAsBefore(la);
check(await laNamesModel(la, 'wallTypes.key', 'arch-model'), 'and so are the wall types');
await la.keyboard.press('Escape');

// 3b2. One wall's parameters held, another wall selected and its own shown; then the first's come:
// the second's stay shown (core/state.js, readInBackground keeps an answer only while its mark still
// names it). A new opening, so that neither wall's parameters are in hand.
await laOpenPackage(la);
await laOpenModel(la, 'arch-model');
const laOther = await la.evaluate(
  () => [...window.spare.elements.values()].find((piece) => piece.el.kind === 'wall' && piece.el.id !== 'W-101')?.el.id ?? null,
);
check(Boolean(laOther), `a second wall is drawn beside W-101 (${laOther})`);
const laFirst = await laHold(la, '**/models/arch-model/parameters/W-101');
try {
  await la.evaluate(() => select('W-101'));
  await until(async () => laFirst.asked(), (n) => n >= 1, "W-101's parameters are asked for");
  await la.evaluate((id) => select(id), laOther);
  await la.waitForFunction((id) => window.spare.params?.view.element === id, laOther, { timeout: 15000 });
  const answers = await laAnswers(la, 'parameters/W-101');
  laFirst.release();
  await laAnswered(la, 'parameters/W-101', answers);
  const shown = await la.evaluate(() => window.spare.params?.view.element ?? null);
  check(shown === laOther, `W-101's parameters come once ${laOther} is selected and shown, and ${laOther}'s stay shown (${shown})`);
} finally {
  await laFirst.drop();
}
await la.keyboard.press('Escape');

// 3c. A tool's types, read when its palette is drawn and again by the gesture that draws with them,
// both held, and a package opened before they come: neither answer is kept, and nothing is drawn or
// said; back on the Arch model the tool reads them again, its mark naming an opening that is over
// (core/state.js, readInBackground; each tool's types read now). A straight layered wall in
// view takes the curtain wall tool's embedding click, and its click on a wall's face.
const laHostAt = (across = 0.5) =>
  la.evaluate((share) => {
    for (const piece of window.spare.elements.values()) {
      if (piece.el.recipe?.op !== 'wall.layered' || !piece.shape) continue;
      const r = document.querySelector(`g.element[data-id="${piece.el.id}"] .body`)?.getBoundingClientRect();
      if (!r || !r.width || !r.height || Math.max(r.width, r.height) < 4 * Math.min(r.width, r.height)) continue;
      // Along the wall to its middle, and across its thickness to `share` of it (a side of its line).
      const at = r.width > r.height
        ? { x: r.left + r.width / 2, y: r.top + r.height * share }
        : { x: r.left + r.width * share, y: r.top + r.height / 2 };
      if (document.elementFromPoint(at.x, at.y)?.closest('#pv-canvas svg')) return at;
    }
    return null;
  }, across);
const laSketch = async () => {
  for (const [x, y] of [[6000, 5000], [9000, 5000], [9000, 7000], [6000, 5000]]) await laClick(la, x, y);
  await la.keyboard.press('Enter');
};
const laCases = [
  {
    tool: 'wall',
    what: "the wall tool's second click",
    gesture: async () => {
      await laClick(la, 6000, 6000);
      await laClick(la, 9000, 6000);
    },
  },
  { tool: 'ceiling', what: 'a click with the ceiling tool', gesture: () => laClick(la, 3000, 4000) },
  {
    tool: 'curtain',
    mode: 'embed',
    what: 'a click on a wall with the curtain wall tool set to embed',
    gesture: async () => {
      const at = await laHostAt();
      check(Boolean(at), 'a straight layered wall is drawn in view, to embed a curtain wall in');
      await la.mouse.click(at.x, at.y);
    },
  },
  {
    tool: 'curtain',
    mode: 'face',
    what: "a click on a side of a wall with the curtain wall tool set to a wall's face",
    gesture: async () => {
      const at = await laHostAt(0.25);
      check(Boolean(at), 'a straight layered wall is drawn in view, to cover a face of');
      await la.mouse.click(at.x, at.y);
    },
  },
  {
    tool: 'curtain',
    mode: 'draw',
    what: "the curtain wall tool's second click",
    gesture: async () => {
      await laClick(la, 6000, 7000);
      await laClick(la, 9000, 7000);
    },
  },
  { tool: 'floor', what: 'Enter on a closed floor sketch', gesture: laSketch },
  { tool: 'roof', what: 'Enter on a closed roof sketch', gesture: laSketch },
];
await laOpenPackage(la);
for (const { tool, mode, what, gesture } of laCases) {
  const path = `arch-model/${tool}-types`;
  const hold = await laHold(la, `**/models/${path}`);
  try {
    await laOpenModel(la, 'arch-model');
    // As the palette's Place list sets it: the list is drawn only once the types are in.
    if (mode) await la.evaluate((m) => { window.spare.curtainTool.mode = m; }, mode);
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => hold.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${tool} types`);
    await gesture();
    await until(async () => hold.asked(), (n) => n >= 2, `${what} asks for them itself, to draw with`);
    await laOpenPackage(la);
    const before = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    const answers = await laAnswers(la, path);
    hold.release();
    await laAnswered(la, path, answers, 2);
    const after = await la.evaluate(
      (t) => ({
        counter: window.spare.counter,
        toast: document.getElementById('toast-m')?.textContent ?? '',
        kept: window.spare[`${t}Types`]?.key ?? null,
      }),
      tool,
    );
    check(
      after.counter === before.counter && after.toast === before.toast,
      `${what}: its ${tool} types come once a package is open, and nothing is drawn or said (${after.counter - before.counter} edits; it says "${after.toast}")`,
    );
    check(after.kept === null, `and the Arch model's ${tool} types are not kept (${after.kept})`);
  } finally {
    await hold.drop();
  }
  await la.keyboard.press('Escape');
}
await laOpenModel(la, 'arch-model');
await la.evaluate(() => { window.spare.curtainTool.mode = 'draw'; });
for (const tool of ['wall', 'ceiling', 'curtain', 'floor', 'roof']) {
  await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
  check(await laNamesModel(la, `${tool}Types.key`, 'arch-model'), `back on the Arch model, the ${tool} tool reads the model's ${tool} types again and has them`);
  await la.keyboard.press('Escape');
}

// 3c2. The same gestures, but the Arch model opened again (after a package) before their types come:
// what was asked in the earlier opening is not drawn into the new one, though it is the same model
// (each tool's types read now compares the opening, core/open.js's counter, not the model).
for (const { tool, mode, what, gesture } of laCases) {
  const path = `arch-model/${tool}-types`;
  const hold = await laHold(la, `**/models/${path}`);
  try {
    await laOpenModel(la, 'arch-model');
    if (mode) await la.evaluate((m) => { window.spare.curtainTool.mode = m; }, mode);
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => hold.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${tool} types`);
    await gesture();
    await until(async () => hold.asked(), (n) => n >= 2, `${what} asks for them itself, to draw with`);
    await laOpenPackage(la);
    await laOpenModel(la, 'arch-model');
    const before = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    const answers = await laAnswers(la, path);
    const held = hold.asked();
    hold.release();
    await laAnswered(la, path, answers, held);
    const after = await la.evaluate(() => ({ counter: window.spare.counter, toast: document.getElementById('toast-m')?.textContent ?? '' }));
    check(
      after.counter === before.counter && after.toast === before.toast,
      `${what}, the Arch model opened again before its ${tool} types came: nothing is drawn or said in the new opening (${after.counter - before.counter} edits; it says "${after.toast}")`,
    );
  } finally {
    await hold.drop();
  }
  await la.keyboard.press('Escape');
}
await la.evaluate(() => { window.spare.curtainTool.mode = 'draw'; });

// 3c3. A floor's and a roof's sketch, closed but not yet made, and the Arch model left for a package
// and opened again: the sketch is gone, and Enter in the new opening makes nothing of it
// (tools/architecture/floor.js, forgotten with the model; the roof tool draws on the same sketch).
for (const tool of ['floor', 'roof']) {
  await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
  await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
  check(await laHasOpen(la, `${tool}Types.key`), `the ${tool} tool has the Arch model's ${tool} types`);
  for (const [x, y] of [[6000, 5000], [9000, 5000], [9000, 7000], [6000, 5000]]) await laClick(la, x, y);
  const ready = await la.locator('#hint').textContent();
  check(ready.includes('Enter to make'), `the ${tool} sketch is closed, ready to be made (the hint says "${ready}")`);
  // The tool stays chosen (choosing it again would drop the sketch itself).
  await laOpenPackage(la);
  await laOpenModel(la, 'arch-model');
  check(await la.evaluate((t) => S.tool === t, tool), `the ${tool} tool is still the one in use`);
  check(await laHasOpen(la, `${tool}Types.key`), `opened again, the ${tool} tool has the Arch model's ${tool} types`);
  // The plan, and with it the hint, is drawn again once the opening is over: until then it is the package's.
  const named = `${tool[0].toUpperCase()}${tool.slice(1)}:`;
  await la.waitForFunction((n) => document.querySelector('#hint')?.textContent.startsWith(n), named, { timeout: 15000 });
  const hint = await la.locator('#hint').textContent();
  check(!hint.includes('Enter to make'), `the ${tool} sketch of the earlier opening is gone (the hint says "${hint}")`);
  await la.evaluate(() => document.activeElement?.blur());
  const before = await la.evaluate(() => window.spare.counter);
  await la.keyboard.press('Enter');
  const after = await la.evaluate(() => window.spare.counter);
  check(after === before, `and Enter makes nothing of it (${after - before} edits)`);
  await la.keyboard.press('Escape');
}

// 3d. The Arch opening's read of its grids, and then of Workshop's parts, each held, and a package
// opened before it comes: nothing more is read of the model left for them (tools/architecture/grid.js,
// tools/workshop/elements.js).
await laOpenPackage(la);
for (const [kind, what] of [['grid', 'its grids'], ['workshop.part', "Workshop's parts"]]) {
  const path = `kind/${kind}`;
  const hold = await laHold(la, `**/models/arch-model/${path}`);
  try {
    await la.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
    await until(async () => hold.asked(), (n) => n >= 1, `the Arch opening asks for ${what}`);
    await laOpenPackage(la);
    const reads = await laReadsNow(la);
    const answers = await laAnswers(la, path);
    hold.release();
    await laAnswered(la, path, answers);
    const more = await laReadsOf(la, reads, 'arch-model');
    check(more.length === 0, `${what} come once a package is open, and nothing more is read of the Arch model for them (${more.join(' ')})`);
  } finally {
    await hold.drop();
  }
}

// 3e. A read that fails frees its mark, so the next use asks again and no tool is left loading: the wall
// types the wall tool reads, and the library the family tool lists, each held and then failed, in a new
// opening; the tool chosen again reads them again and has them (core/state.js, readInBackground;
// tools/architecture/family.js, which reads the library through it). There is no retry of its own.
for (const [tool, path, kept] of [['wall', 'wall-types', 'wallTypes'], ['family', 'families', 'library']]) {
  const fail = await laHoldFirst(la, `**/models/arch-model/${path}`, { status: 404 });
  try {
    await laOpenModel(la, 'arch-model');
    await la.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
    await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => fail.asked(), (n) => n >= 1, `the ${tool} tool asks for the Arch model's ${path}`);
    const answers = await laAnswers(la, `arch-model/${path}`);
    fail.release();
    await laAnswered(la, `arch-model/${path}`, answers);
    await la.keyboard.press('Escape');
    await la.click(`#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:${tool}"]`);
    await until(async () => fail.asked(), (n) => n >= 2, `the read failed, and the ${tool} tool chosen again asks again`);
    check(await laHasOpen(la, `${kept}.key`), `and has them: it is not left loading (${fail.asked()} asks)`);
  } finally {
    await fail.drop();
  }
  await la.keyboard.press('Escape');
}
// The library's read held in one opening, and the Arch model opened again before it comes: the new
// opening reads the library itself, and the earlier answer (changed here to an empty list, so that it
// shows) is not put over it.
const laLibrary = await laHoldFirst(la, '**/models/arch-model/families', { json: () => [] });
try {
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:family"]');
  await until(async () => laLibrary.asked(), (n) => n >= 1, 'the family tool asks for the library');
  await la.keyboard.press('Escape');
  await laOpenPackage(la);
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:family"]');
  await until(async () => laLibrary.asked(), (n) => n >= 2, 'opened again, the Arch model reads the library itself');
  check(await laHasOpen(la, 'library.key'), 'and has it');
  const answers = await laAnswers(la, 'arch-model/families');
  laLibrary.release();
  await laAnswered(la, 'arch-model/families', answers);
  const now = await la.evaluate(() => window.spare.library?.list.length ?? null);
  check(now > 0 && (await laOfOpen(la, 'library.key')), `the earlier opening's answer comes after, and the library listed stays the new opening's (${now} families)`);
} finally {
  await laLibrary.drop();
}
await la.keyboard.press('Escape');

// 3g. The area schemes the browser lists and the next number the room tool offers, read in one opening
// of the Arch model and held in the next: until the next opening's come, neither is given from the
// earlier one (tools/architecture/area.js, room.js).
// What the room tool and the browser show, read off the page.
const laOffered = () =>
  la.evaluate(() => {
    const browser = document.querySelector('#browser');
    return {
      number: document.querySelector('#pv-side [data-key="room-tool-number"]')?.value ?? null,
      schemes: Boolean(browser?.querySelector('[data-key="new-areaplan-scheme"]')) || Boolean(browser?.textContent.includes('Add an area scheme to make an area plan.')),
    };
  });
await laOpenModel(la, 'arch-model');
await la.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:room"]');
const laFirstOffered = await until(laOffered, (now) => now.number && now.schemes, 'the room tool offers the next number, and the browser lists the area schemes');
check(Boolean(laFirstOffered), `in this opening the room tool offers ${laFirstOffered?.number}`);
await la.keyboard.press('Escape');
await laOpenPackage(la);
const laRooms = await laHold(la, '**/models/arch-model/rooms');
const laAreas = await laHold(la, '**/models/arch-model/areas');
try {
  await laOpenModel(la, 'arch-model');
  await la.click('#ribbon [data-rb-body="arch"] [data-act="dtool"][data-a="architecture:room"]');
  await until(async () => laRooms.asked(), (n) => n >= 1, 'the room tool asks for the next number again');
  await until(async () => laAreas.asked(), (n) => n >= 1, 'the browser asks for the area schemes again');
  const shown = await laOffered();
  check(shown.number === '', `while the new opening's number is held, the room tool offers none from the earlier one ("${shown.number}")`);
  check(!shown.schemes, "and the browser lists no area schemes of the earlier opening: it waits for the new one's");
} finally {
  await laRooms.drop();
  await laAreas.drop();
}
await la.keyboard.press('Escape');
await la.context().close();

// 4. Anna's move of a wall Ben is working on is turned back, and her page asks for the wall's last
// record; Ben moves the wall before it comes. His move, applied where the wall is, stays: the older
// record that comes after it is not put over it (core/channel.js, turnBack).
// Ben's page holds the wall only once its record, its filling and its shape are in (core/shapes.js,
// loadPiece), and the server's answer to his move (his `pending` emptied) says only that the server
// took it: the entry that says what the move made comes on its own, in either order with that answer
// (the server's socket sends each as it comes). A page still building what it shows has not drawn the
// wall yet when that answer comes: Ben's, which this step moves from Level 2 to Level 1, builds every
// piece of Level 1 again, each in the page on the kernel's run, and read the wall there as absent
// (issue #1522). So his page's fillings of the wall are held here, which makes that order every time,
// and what his page holds of the wall is read once it holds the record his move made.
// Each entry that changes the wall has his page load it (core/channel.js, apply): the draw's, and then
// the move's, whose record his page asks for once it has applied the move, which drops any older load
// of the wall still on its way (noteChange). The wall is drawn once his page has Level 1's listing,
// which so cannot name it: those two are its only loads there, and each asks for its filling in turn.
// The move's filling is let through first, and the drawn wall's only once his page holds the move's
// record: that older load, its shape built, is then dropped, not put over his move (core/shapes.js,
// loadPiece: a load a later change has overtaken). What he holds is read once his page applies no
// entry (`spare.applying`): every load of the wall has ended, built or dropped.
// He draws only once his page has the listing in hand, not just on its way in: a page that reads a
// listing from before the log's head (regeneration behind it) asks the server for the log since
// then (core/shapes.js, loadPieces; core/channel.js, watchSince), and the server sends again every
// entry since then it has sent. Asked after the draw, that would bring the draw's entry a second
// time, and his page, its first load of the wall held at its filling, would load the drawn wall
// again: that load's filling, not his move's, would be the second let through, and his move's held
// (issue #1522). A read is in `spare.asking` once his page has it, and by then it has asked.
const laBenListed = await ben.evaluate(() => window.spare.asking.filter((a) => a.path.startsWith('arch-model/area?level=1&')).length);
for (const page of [anna, ben]) await page.click('#browser [data-act="view"][data-a="l1"]');
await ben.waitForFunction(
  (n) => window.spare.asking.filter((a) => a.path.startsWith('arch-model/area?level=1&')).length > n,
  laBenListed,
  { timeout: 15000 },
);
const laBenFill = await laHold(ben, '**/models/arch-model/filled/LA-W');
try {
  await ben.evaluate(() =>
    window.spare.edit('wall.draw', { element: 'LA-W', type: 'wall-concrete-200', level: '1', start: ['-2000', '-2300'], end: ['1000', '-2300'], height: '2700 mm' }),
  );
  await ben.waitForFunction(() => window.spare.pending.length === 0);
  await anna.waitForFunction(() => window.spare.elements.get('LA-W')?.hash, null, { timeout: 15000 });
  await laBenFill.whenAsked(1, "Ben's page has the drawn wall's record and asks for its filling");
  await ben.evaluate(() => window.spare.edit('element.claim', { element: 'LA-W' }));
  await ben.waitForFunction(() => window.spare.pending.length === 0);
  await anna.waitForFunction(() => window.spare.claims.get('LA-W')?.person === 'ben');
  const laHash = await anna.evaluate(() => window.spare.elements.get('LA-W').hash);
  const laPlaced = await anna.evaluate(() => window.spare.elements.get('LA-W').el.placement);
  const laRecord = await laHold(anna, `**/models/arch-model/record/${laHash}`);
  try {
    await anna.evaluate((p) => window.spare.edit('element.move', { element: 'LA-W', placement: { ...p, y: p.y + 100 } }), laPlaced);
    await until(async () => laRecord.asked(), (n) => n >= 1, "Anna's move is turned back, and her page asks for the wall's last record");
    // No filling Ben's page asked for before is still out (one out asks again when it comes back,
    // for the entries after it): what is asked from his move on is his move's.
    await ben.waitForFunction(() => ![...window.spare.elements.values()].some((piece) => piece.filling), null, { timeout: 15000 });
    // What Ben's page asks the server for, in order, from his move on, and the pieces his move's
    // entry changes (the wall, and any wall whose joint the server rewrote), as the log sends it.
    await ben.evaluate(() => {
      const asks = (window.laAsks = []);
      const was = window.fetch;
      window.laFetchWas = was;
      window.fetch = (...args) => {
        const url = String(args[0]?.url ?? args[0]);
        // With the entry that set the ask off, as the page tags it while the ask is out (C.askedFor).
        const id = url.match(/\/filled\/([^/?]+)/)?.[1];
        asks.push([performance.now(), url, id ? (window.spare.askedFor.get(id) ?? null) : null]);
        return was(...args);
      };
      window.laMoved = null;
      window.laMoveSeq = null;
      window.laMoveAt = null;
      // Every entry the log sends meanwhile, with when it came and the pieces it changed: an entry's
      // own loads go ahead of the asks again it sets off, so a piece another entry changed may be
      // asked for before LA-W's filling; a piece no entry changed may not.
      window.laEntries = [];
      const sendWas = WebSocket.prototype.send;
      WebSocket.prototype.send = function (data) {
        WebSocket.prototype.send = sendWas;
        this.addEventListener('message', (m) => {
          try {
            const got = JSON.parse(m.data);
            if (got.t === 'entry' && got.entry) window.laEntries.push([performance.now(), got.entry.seq, got.entry.cmd, (got.entry.changes ?? []).map((c) => c.piece)]);
            if (got.t === 'entry' && got.entry?.cmd === 'element.move' && got.entry.args?.element === 'LA-W') {
              window.laMoved = got.entry.changes.map((c) => c.piece);
              window.laMoveSeq = got.entry.seq;
            }
          } catch {
            // not a message of the log
          }
        });
        return sendWas.call(this, data);
      };
    });
    // The asks of the wall's filling so far: the move's load asks the next one (a page that read the
    // log again may have loaded the drawn wall a second time, issue #1522, so it need not be the 2nd).
    const laMoveAsk = laBenFill.asked() + 1;
    await ben.evaluate((p) => {
      window.laMoveAt = performance.now();
      window.spare.edit('element.move', { element: 'LA-W', placement: { ...p, y: p.y + 500 } });
    }, laPlaced);
    await ben.waitForFunction(() => window.spare.pending.length === 0);
    check(
      await ben.evaluate(() => !window.spare.elements.has('LA-W')),
      "the server has taken Ben's move, and his page, its filling of the wall still held, holds nothing of it yet",
    );
    await laBenFill.whenAsked(laMoveAsk, "Ben's page applies his move, and the load of the record it made asks for the wall's filling");
    // His move has every wall that reads records filled again; those asks wait for the load of the
    // record the move made, so it is not queued behind them (it once waited past 15 s on a shared
    // runner: core/shapes.js, fillAgain's `first`).
    // The ask the move's load makes: the first of the moved wall's filling after the move (the route
    // counts every ask, and one may come before the move: a page that reads the log again loads the
    // drawn wall again, issue #1522).
    await ben
      .waitForFunction(() => window.laAsks.some(([at, url]) => at >= window.laMoveAt && /\/filled\/LA-W(\?|$)/.test(url)), null, { timeout: 15000 })
      .catch(() => null);
    // The move's load is held here until LA-W's filling is let through.
    laBenFill.letThrough(laMoveAsk);
    // Ben's page holds the record his move made: a record of the wall that is not the one it was drawn as.
    await ben.waitForFunction(
      (drawn) => {
        const hash = window.spare.elements.get('LA-W')?.hash;
        return Boolean(hash) && hash !== drawn;
      },
      laHash,
      { timeout: 15000 },
    );
    const laMoved = await ben.evaluate(() => window.spare.elements.get('LA-W').hash);
    await anna.waitForFunction((hash) => window.spare.elements.get('LA-W')?.hash === hash, laMoved, { timeout: 15000 });
    const answers = await laAnswers(anna, `record/${laHash}`);
    laRecord.release();
    await laAnswered(anna, `record/${laHash}`, answers);
    const now = await anna.evaluate(() => window.spare.elements.get('LA-W').el.placement);
    check(
      now.x === laPlaced.x && now.y === laPlaced.y + 500,
      `the record comes after Ben's move, and Anna's page keeps the wall where he moved it (${JSON.stringify(now)}, from ${JSON.stringify(laPlaced)})`,
    );
    laBenFill.release();
    await ben.waitForFunction(() => !window.spare.applying.get('arch-model')?.size, null, { timeout: 15000 });
    // The asks again his move set off (every wall his page holds that reads records) wait for the
    // loads ahead of them, the drawn wall's held filling among them, so they come once it is let
    // through: the order is judged then, on them and not on none.
    await ben
      .waitForFunction(() => window.laMoveSeq !== null && window.laAsks.some(([at, , by]) => at >= window.laMoveAt && by === window.laMoveSeq), null, { timeout: 15000 })
      .catch(() => null);
    const laBenAsked = await ben.evaluate(() => {
      window.fetch = window.laFetchWas;
      const from = window.laMoveAt;
      const after = window.laAsks
        .filter(([at]) => at >= from)
        .map(([at, url, by]) => [Math.round(at - from), url.match(/\/filled\/([^/?]+)/)?.[1], by])
        .filter(([, id]) => id);
      const first = after.findIndex(([, id]) => id === 'LA-W');
      const earlier = window.laAsks.filter(([at, url]) => at < from && /\/filled\/LA-W(\?|$)/.test(url)).map(([at]) => Math.round(at - from));
      const until = first >= 0 ? from + after[first][0] : performance.now();
      const heard = window.laEntries.filter(([at]) => at <= until).map(([at, seq, cmd, pieces]) => ({ ms: Math.round(at - from), seq, cmd, pieces }));
      const ahead = first < 0 ? after : after.slice(0, first);
      return {
        before: ahead.map(([, id, by]) => `${id}${by === null ? '' : ` (${by})`}`),
        moveFirst: ahead.filter(([, , by]) => by === window.laMoveSeq).map(([, id]) => id),
        moveAsks: after.filter(([, , by]) => by === window.laMoveSeq).length,
        moveSeq: window.laMoveSeq,
        asked: first >= 0, at: first >= 0 ? after[first][0] : null, earlier, moved: window.laMoved, heard };
    });
    // Every ask again the move set off (the page tags each with its entry) comes after LA-W's; an ask
    // another entry set off, or a load, may come before.
    check(
      Array.isArray(laBenAsked.moved) && laBenAsked.asked && laBenAsked.moveAsks > 0 && laBenAsked.moveFirst.length === 0,
      `Ben's page asks for the moved wall's filling before any ask again his move sets off (the move, entry ${laBenAsked.moveSeq}, changes ${JSON.stringify(laBenAsked.moved)} and set off ${laBenAsked.moveAsks} asks; asked after the move before LA-W's, with the entry that set each off, ${JSON.stringify(laBenAsked.before)}, of them the move's ${JSON.stringify(laBenAsked.moveFirst)}; entries heard ${JSON.stringify(laBenAsked.heard).slice(0, 1500)}; LA-W's asked ${laBenAsked.at} ms after the move; its fillings asked before the move, ms ${JSON.stringify(laBenAsked.earlier)}; the route counted ${laBenFill.asked()}, the move's being ask ${laMoveAsk})`,
    );
    const kept = await ben.evaluate(() => window.spare.elements.get('LA-W')?.hash ?? null);
    check(
      kept === laMoved,
      `and the filling of the wall as he drew it, let through once his page holds his move's record, is dropped when its load ends: his page keeps his move's record (${kept})`,
    );
  } finally {
    await laRecord.drop();
  }
} finally {
  await laBenFill.drop();
}
await ben.evaluate(() => window.spare.edit('element.release', { element: 'LA-W' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);

// 4b. Anna's change of a Workshop part Ben is working on is turned back, and her page asks for the
// part's last record; she opens a package before it comes. The record, when it comes, changes nothing
// there, and Workshop is told of no turned-back change in the package (tools/workshop/elements.js).
const laPart = await anna.evaluate(() => window.spare.workshop.elements().find((el) => el.kind === 'workshop.part') ?? null);
check(Boolean(laPart), `the Arch model holds a Workshop part (${laPart?.id})`);
await ben.evaluate((id) => window.spare.edit('element.claim', { element: id }), laPart.id);
await ben.waitForFunction(() => window.spare.pending.length === 0);
await anna.waitForFunction((id) => window.spare.claims.get(id)?.person === 'ben', laPart.id);
await anna.evaluate(() => {
  const c = window.spare;
  c.laTurnedBack = [];
  c.laStopListening = c.workshop.subscribe((why) => {
    if (why.turnedBack) c.laTurnedBack.push(why.turnedBack);
  });
});
const laPartRecord = await laHold(anna, '**/models/arch-model/record/*');
try {
  await anna.evaluate((part) => window.spare.workshop.set(part.id, part.name, part.recipe), laPart);
  await until(async () => laPartRecord.asked(), (n) => n >= 1, "Anna's change of the part is turned back, and her page asks for its last record");
  await laOpenPackage(anna);
  const path = laPartRecord.path();
  const answers = await laAnswers(anna, path);
  laPartRecord.release();
  await laAnswered(anna, path, answers);
  const told = await anna.evaluate(() => window.spare.laTurnedBack);
  check(told.length === 0, `the record comes once a package is open, and Workshop is told of no turned-back change there (${told.join(' ')})`);
} finally {
  await laPartRecord.drop();
  await anna.evaluate(() => window.spare.laStopListening());
}
await ben.evaluate((id) => window.spare.edit('element.release', { element: id }), laPart.id);
await ben.waitForFunction(() => window.spare.pending.length === 0);
await laOpenModel(anna, 'arch-model');

// 5. Dan between his two hubs. A hub's read held while he goes back to the other; then a project's
// read held the same way; then his model's opening held at its claims while he leaves for the other
// hub: each answer, when it comes, changes nothing of where he is (core/hub.js, core/open.js).
const laDanOn = async (project, model) => {
  const on = await dan
    .waitForFunction(
      ([p, m]) => {
        const c = window.spare;
        if (c.project !== p || !c.data || !c.connected) return false;
        return m === null || (c.model?.id === m && c.warnings !== null && c.warningsSettled());
      },
      [project, model],
      { timeout: 25000 },
    )
    .then(() => true, () => false);
  if (on) return;
  const held = await dan.evaluate(() => ({
    hub: window.spare.hub?.id,
    project: window.spare.project,
    data: Boolean(window.spare.data),
    connected: window.spare.connected,
    model: window.spare.model?.id ?? null,
  }));
  throw new Error(`Dan's page is not on ${project}${model ? `, ${model} open to the end` : ''}: ${JSON.stringify(held)}`);
};
const laDanTo = async (hub) => {
  const before = await laAnswers(dan, `hubs/${hub}`);
  await dan.locator('#stack-hub').selectOption(hub);
  await laAnswered(dan, `hubs/${hub}`, before);
};
const laDanNow = () =>
  dan.evaluate(() => ({
    hub: window.spare.hub?.name,
    project: window.spare.project,
    data: window.spare.data?.project.name,
    shown: document.getElementById('stack-project').textContent,
    model: window.spare.model?.id ?? null,
    claims: window.spare.claims.size,
    connection: window.spare.socket === window.spare.laSocket,
  }));
const laKeepSocket = () => dan.evaluate(() => { window.spare.laSocket = window.spare.socket; });
// Section 4 left Dan on the package he took: his own model first.
await dan.locator('[data-act="stackmodel"][data-model="structure-model"]').click();
await laDanOn('example-1-bridged', 'structure-model');

const laHub = await laHold(dan, '**/api/hubs/company-1');
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laHub.asked(), (n) => n >= 1, "Dan's switch to Company 1 asks for the hub");
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'hubs/company-1');
  laHub.release();
  await laAnswered(dan, 'hubs/company-1', answers);
  const now = await laDanNow();
  check(
    now.hub === 'Company 2' && now.project === 'example-1-bridged' && now.model === 'structure-model' && now.connection,
    `Company 1's answer comes once Dan is back in Company 2, and he stays there, in his model, on the same connection (${JSON.stringify(now)})`,
  );
} finally {
  await laHub.drop();
}

const laProject = await laHold(dan, '**/api/projects/example-1');
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laProject.asked(), (n) => n >= 1, "Dan's switch to Company 1 opens its project, and asks for it");
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'projects/example-1');
  laProject.release();
  await laAnswered(dan, 'projects/example-1', answers);
  const now = await laDanNow();
  check(
    now.project === 'example-1-bridged' && now.data === 'Example model 1 (bridged)' && now.shown === now.data,
    `Example model 1's answer comes once Dan is back in his own project, and it is not taken as his project's (${JSON.stringify(now)})`,
  );
  check(now.model === 'structure-model' && now.connection, 'and his model stays open, on the same connection: the project is not opened again');
} finally {
  await laProject.drop();
}

// His model's opening held at its claims while he leaves for Company 1. The model holds a claim of his,
// set up here, so that its claims, if kept, would show; and by the time they come he has gone on to
// the project's files, so that the overtaken opening, if it went on, would take him back to the plan
// (core/hub.js, openProject once its model has opened).
const laClaimed = await dan.evaluate(() => [...window.spare.elements.keys()].sort()[0] ?? null);
check(Boolean(laClaimed), `Dan's model has an element for him to claim (${laClaimed})`);
await dan.evaluate((id) => window.spare.edit('element.claim', { element: id }), laClaimed);
await dan.waitForFunction(() => window.spare.pending.length === 0);
await dan.waitForFunction((id) => window.spare.claims.get(id)?.person === 'dan', laClaimed);
await laDanTo('company-1');
await laDanOn('example-1', null);
const laClaims = await laHold(dan, '**/models/structure-model/claims');
try {
  await dan.locator('#stack-hub').selectOption('company-2');
  await until(async () => laClaims.asked(), (n) => n >= 1, "Dan's model, opening in Company 2, asks for its claims");
  await laDanTo('company-1');
  await laDanOn('example-1', null);
  await dan.evaluate(() => go('files'));
  await dan.waitForFunction(() => S.screen === 'files');
  const answers = await laAnswers(dan, 'structure-model/claims');
  laClaims.release();
  await laAnswered(dan, 'structure-model/claims', answers);
  const now = await laDanNow();
  check(
    now.project === 'example-1' && now.model === null && now.claims === 0,
    `his model's claims come once he is in Company 1, and the opening they were for goes no further (${JSON.stringify(now)})`,
  );
  const shown = await dan.evaluate(() => ({ screen: S.screen, hash: location.hash }));
  check(shown.hash === '#files', `and he stays on the project's files, not taken back to the plan (${JSON.stringify(shown)})`);
} finally {
  await laClaims.drop();
}

// His project's read held while he goes to Company 1 and back, so that the same project is opened again.
// The first read's answer (changed here, so that it shows if taken) comes last and is not taken: it was
// asked for an opening that is over (core/hub.js, refreshProject).
const laAgain = await laHoldFirst(dan, '**/api/projects/example-1-bridged', {
  json: (data) => ({ ...data, project: { ...data.project, name: 'An answer for an opening that is over' } }),
});
try {
  await dan.locator('#stack-hub').selectOption('company-2');
  await until(async () => laAgain.asked(), (n) => n >= 1, "Dan's switch to Company 2 opens his project, and asks for it");
  await laDanTo('company-1');
  await laDanOn('example-1', null);
  await laDanTo('company-2');
  await laDanOn('example-1-bridged', 'structure-model');
  await laKeepSocket();
  const answers = await laAnswers(dan, 'projects/example-1-bridged');
  laAgain.release();
  await laAnswered(dan, 'projects/example-1-bridged', answers);
  const now = await laDanNow();
  check(
    now.data === 'Example model 1 (bridged)' && now.shown === now.data && now.model === 'structure-model' && now.connection,
    `the first opening's answer comes once he has opened his project again, and is not taken (${JSON.stringify(now)})`,
  );
} finally {
  await laAgain.drop();
}

// A project's read held while he goes to a hub with no projects (Company 2's answer changed here to list
// none: no one in the seed has such a hub). The project's answer, when it comes, opens nothing: the page
// holds no project, no connection and no model (core/hub.js, closing a project moves its openings on).
const laPending = await laHold(dan, '**/api/projects/example-1');
const laNoProjects = async (route) => {
  const response = await route.fetch();
  const hub = await response.json();
  await route.fulfill({ status: response.status(), json: { ...hub, projects: [] } }); // not the server's headers: its length is not theirs
};
try {
  await dan.locator('#stack-hub').selectOption('company-1');
  await until(async () => laPending.asked(), (n) => n >= 1, "Dan's switch to Company 1 opens its project, and asks for it");
  await dan.route('**/api/hubs/company-2', laNoProjects);
  await laDanTo('company-2');
  await dan.waitForFunction(() => window.spare.hub?.id === 'company-2' && window.spare.project === null);
  const answers = await laAnswers(dan, 'projects/example-1');
  laPending.release();
  await laAnswered(dan, 'projects/example-1', answers);
  const now = await dan.evaluate(() => ({
    hub: window.spare.hub?.name,
    project: window.spare.project,
    data: Boolean(window.spare.data),
    socket: Boolean(window.spare.socket),
    model: window.spare.model?.id ?? null,
  }));
  check(
    now.hub === 'Company 2' && now.project === null && !now.data && !now.socket && now.model === null,
    `Example model 1's answer comes once Dan is in a hub with no projects, and opens nothing there (${JSON.stringify(now)})`,
  );
} finally {
  await dan.unroute('**/api/hubs/company-2', laNoProjects);
  await laPending.drop();
}
await laDanTo('company-1');
await laDanOn('example-1', null);
await laDanTo('company-2');
await laDanOn('example-1-bridged', 'structure-model');
pass('and back in Company 2 his model opens to the end');
await dan.evaluate((id) => window.spare.edit('element.release', { element: id }), laClaimed);
await dan.waitForFunction(() => window.spare.pending.length === 0);
}

