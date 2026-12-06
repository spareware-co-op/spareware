console.log('\n   A read of the warnings that never answers, or fails, is asked again');
// Covers: app/tools/project/warnings.js crates/construct-warnings/ crates/construct-api/src/cloud/warnings.rs
{
// A read that hangs is given up after the page's limit and asked again about a second later; a read
// that fails is asked once more and then left until the next entry, never in a loop; a read on its
// way is the only one, and an entry that lands inside it makes one more follow it; leaving a model
// aborts its read and clears what the page held of reading, so the next model's warnings are not
// kept waiting. Every step is held or failed on the page's side, so each fails if the page does
// otherwise, however fast the computer.
const wrUrl = '**/models/arch-model/warnings';
const wrOk = () =>
  anna.evaluate(() => window.spare.asking.filter((a) => a.path.endsWith('/warnings') && a.status === 200).length);
const wrReads = () => anna.evaluate(() => window.spare.warnReads.map((r) => ({ at: r.at, end: r.end, ok: r.ok })));
const wrEntries = () => anna.evaluate(() => window.spare.warnEntries);
const wrSettled = () => anna.waitForFunction(() => window.spare.warningsSettled(), null, { timeout: 25000 });
const wrAgree = () =>
  anna.evaluate(async () => {
    const c = window.spare;
    const server = await fetch(`/api/projects/${c.project}/models/${c.model.id}/warnings`).then((r) => r.json());
    const ids = (list) => JSON.stringify((list ?? []).map((w) => w.identity));
    return ids(server.warnings) === ids(c.warnings);
  });
let wrGrid = 0;
const wrEdit = async () => {
  wrGrid += 1;
  await ben.evaluate(
    (n) => window.spare.edit('grid.create', { grid: `G-wr${n}`, name: `Wr${n}`, x0: `${30000 + 1000 * n}`, y0: '0', x1: `${30000 + 1000 * n}`, y1: '5000' }),
    wrGrid,
  );
  await ben.waitForFunction(() => window.spare.pending.length === 0);
};
const wrLimit = (ms) => anna.evaluate((limit) => { window.spare.warnLimitMs = limit; }, ms);
// Ben's edit reaches Anna's page when her page counts its entry; until then settled says nothing of
// it, since a page at rest is settled. Counting the entry and setting its read due happen together.
const wrArrived = (before) =>
  anna.waitForFunction((n) => window.spare.warnEntries > n, before, { timeout: 15000 });
await wrSettled();

// A read that never answers: given up at the limit, asked again after about a second.
await wrLimit(3000);
let wrHung = 0;
await anna.route(wrUrl, (route) => {
  wrHung += 1;
  // The first never answers; the route stays in place till the retry is over, because taking it away
  // would let a request held in it go on.
  if (wrHung > 1) route.continue();
});
const wrBefore = await wrOk();
const wrEntries0 = await wrEntries();
const wrReads0 = (await wrReads()).length;
await wrEdit();
await until(async () => wrHung, (n) => n >= 1, 'the page asks for the warnings and the request reaches the route');
check(wrHung === 1, 'a read of the warnings that never answers is on its way');
await wrSettled();
await anna.unroute(wrUrl);
check(wrHung === 2, `it was asked again, once (${wrHung} asks)`);
check((await wrOk()) > wrBefore, 'it is given up and asked again, and the second read is answered');
check((await wrEntries()) - wrEntries0 === 1, 'one entry asked for a read, so nothing but the retry asked for the second read');
const [wrGivenUp, wrRetry, ...wrMore] = (await wrReads()).slice(wrReads0);
check(wrMore.length === 0 && wrRetry?.ok === true, 'the hung read and its retry are the only reads, and the retry is answered');
const wrAborted = wrGivenUp.end - wrGivenUp.at;
check(!wrGivenUp.ok && wrAborted >= 2900 && wrAborted <= 5000, `the hung read was given up at the page's limit, 3000 ms (${wrAborted} ms)`);
const wrWaited = wrRetry.at - wrGivenUp.end;
check(wrWaited >= 900 && wrWaited <= 4000, `and asked again about a second later (${wrWaited} ms), not at once`);
check(await wrAgree(), "and Anna's list is the server's");

// A read that fails: asked once more after about a second, then not again.
let wrFailed = 0;
await anna.route(wrUrl, (route) => {
  wrFailed += 1;
  return route.abort();
});
const wrEntries1 = await wrEntries();
const wrReads1 = (await wrReads()).length;
await wrEdit();
await anna.waitForFunction(() => window.spare.warnFailed > 0, null, { timeout: 15000 });
await wrSettled();
check(wrFailed === 2, `a read that fails is asked once more and no more (asked ${wrFailed} times)`);
check((await wrEntries()) - wrEntries1 === 1, 'one entry asked for a read, so only the failure asked for the second read');
const [wrFirstTry, wrSecondTry] = (await wrReads()).slice(wrReads1);
const wrGap = wrSecondTry.at - wrFirstTry.end;
check(wrGap >= 900 && wrGap <= 4000, `the second try came about a second after the first failed (${wrGap} ms), not at once`);
await anna.waitForTimeout(3000);
check(wrFailed === 2, 'and the page does not go on asking while the failures last');
await anna.unroute(wrUrl);
const wrMid = await wrOk();
const wrEntries2 = await wrEntries();
await wrEdit();
await wrArrived(wrEntries2);
await wrSettled();
check((await wrOk()) > wrMid, 'the next entry makes it read again');
check(await wrAgree(), "and Anna's list is the server's again");

// A read held on its way: an entry landing inside it starts no second read, and one follows it.
await wrLimit(15000);
let wrHeld = null;
let wrHeldAsks = 0;
await anna.route(wrUrl, (route) => {
  wrHeldAsks += 1;
  if (wrHeldAsks === 1) wrHeld = route;
  else route.continue();
});
const wrReads2 = (await wrReads()).length;
await wrEdit();
await until(async () => wrHeld, (route) => route !== null, 'the held read reaches the route');
const wrEntries3 = await wrEntries();
await wrEdit(); // lands inside the read that is on its way
// It reaches Anna's page, and the read it asks for comes due (its timer has run) while the held read
// is on its way: whatever the page does with it, it has done by then.
await anna.waitForFunction(
  (n) => window.spare.warnEntries > n && window.spare.warnTimer === null,
  wrEntries3,
  { timeout: 15000 },
);
check(wrHeldAsks === 1, 'an entry landing inside a read of the warnings starts no second read');
const wrOnItsWay = (await wrReads()).slice(wrReads2).filter((read) => read.end === null).length;
check(wrOnItsWay === 1, 'and the page has just the one read on its way');
await wrHeld.continue();
await wrSettled();
check(wrHeldAsks === 2, `and once it is over one more read follows, for the entry that landed inside it (${wrHeldAsks} asks)`);
check(await wrAgree(), "and Anna's list is the server's after it");
await anna.unroute(wrUrl);

// Leaving a model whose read never answers: the next model's warnings do not wait for it.
await wrLimit(8000);
let wrStuck = 0;
await anna.route(wrUrl, () => {
  wrStuck += 1;
});
await wrEdit();
await until(async () => wrStuck, (n) => n >= 1, 'the read of the Arch model reaches the route');
await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
const wrNext = await anna
  .waitForFunction(() => window.spare.model?.id === 'interiors-model' && window.spare.warnings !== null, null, { timeout: 5000 })
  .then(() => true, () => false);
check(wrNext, "after leaving a model whose read never answers, the next model's warnings come without waiting for it");
await wrSettled();
await anna.unroute(wrUrl);

// A failure on one model is not held against the next: the next model's read is tried once more.
// Anna leaves the Arch model for the Interiors model while the Arch model is still opening (its claims
// are held here till she has), as a person on a slow computer does. What the Arch opening goes on to
// do when its claims come must not be done at all: not a third read of the Interiors model's warnings,
// not its claims written over the Interiors model's, not its links, pieces or watches kept.
// Ben holds a claim in the Arch model, so that the two models' claims differ.
await ben.evaluate(() => window.spare.edit('element.claim', { element: 'D-101' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
const wrClaimKeys = (model) =>
  anna.evaluate(
    async (id) => {
      const c = window.spare;
      const claims = await fetch(`/api/projects/${c.project}/models/${id}/claims`).then((r) => r.json());
      return Object.keys(claims).sort();
    },
    model,
  );
const wrArchKeys = await wrClaimKeys('arch-model');
check(wrArchKeys.length > 0, `the Arch model holds a claim (${wrArchKeys.join(' ')}), so its claims are not the Interiors model's`);
let wrClaimsAsked = 0;
let wrReleaseClaims = () => {};
const wrClaimsHeld = new Promise((done) => {
  wrReleaseClaims = done;
});
await anna.route('**/models/arch-model/claims', async (route) => {
  wrClaimsAsked += 1;
  await wrClaimsHeld;
  await route.continue();
});
await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'arch-model');
await until(async () => wrClaimsAsked, (n) => n >= 1, 'the Arch opening asks for its claims');
await wrSettled();
await wrLimit(3000);
await anna.route(wrUrl, (route) => route.abort());
await wrEdit();
await anna.waitForFunction(() => window.spare.warnFailed > 0, null, { timeout: 15000 });
await wrSettled();
let wrOther = 0;
await anna.route('**/models/interiors-model/warnings', (route) => {
  wrOther += 1;
  return route.abort();
});
await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'interiors-model');
await until(async () => wrOther, (n) => n >= 1, 'the next model asks for its warnings');
await wrSettled();
check(wrClaimsAsked === 1, 'the Arch opening is still waiting for its claims, held, while the Interiors model is open: it was overtaken');
// An answer is counted (spare.asking) before the code that asked for it goes on, so once the held
// claims are counted, what the Arch opening does with them on the spot is done. What it would go on
// to do later (its links, then its tools' opening and a third read of the Interiors model's warnings)
// starts with a read, and every read Anna's page asks for is noted as it asks (window.fetch watched):
// so it shows at once, where its answer would come only later.
const wrAnswers = (path) => anna.evaluate((p) => window.spare.asking.filter((a) => a.path === p).length, path);
const wrAnswered = (path, before) =>
  anna.waitForFunction(([p, n]) => window.spare.asking.filter((a) => a.path === p).length > n, [path, before], { timeout: 15000 });
const wrWatchReads = () =>
  anna.evaluate(() => {
    const c = window.spare;
    if (c.readsAsked) return;
    c.readsAsked = [];
    const fetchBefore = window.fetch;
    window.fetch = (path, options) => {
      c.readsAsked.push(String(path));
      return fetchBefore(path, options);
    };
  });
const wrReadsNow = () => anna.evaluate(() => window.spare.readsAsked.length);
// The reads of a model or a package asked since `from`: a package open holds no model, so it asks none.
const wrReadsSince = (from) =>
  anna.evaluate((n) => window.spare.readsAsked.slice(n).filter((path) => path.includes('/models/') || path.includes('/packages/')), from);
await wrWatchReads();
const wrClaimsReads = await wrReadsNow();
const wrClaimsBefore = await wrAnswers('arch-model/claims');
wrReleaseClaims();
await wrAnswered('arch-model/claims', wrClaimsBefore);
// Of any model: what it reads next it asks under the model open by then (its links read names the
// Interiors model), and Anna's page, settled on the Interiors model, asks nothing of its own here.
const wrGoneOn = await wrReadsSince(wrClaimsReads);
check(wrGoneOn.length === 0, `once its claims come, the overtaken Arch opening reads nothing more: not links, nor what follows them (${wrGoneOn.join(' ')})`);
await wrSettled();
check(wrOther === 2, `the failures on the Arch model are not held against the next: its read is tried once more (${wrOther} asks)`);
const wrNow = await anna.evaluate(() => ({
  model: window.spare.model?.id,
  claims: [...window.spare.claims.keys()].sort(),
  links: JSON.stringify(window.spare.links),
  linked: [...window.spare.linked.keys()],
  watching: [...window.spare.watching],
}));
const wrInteriorsLinks = await anna.evaluate(
  (url) => fetch(url).then((r) => r.json()),
  `/api/projects/example-1/models/interiors-model/links`,
);
const wrInteriorsLive = wrInteriorsLinks.filter((link) => link.kind === 'live').map((link) => link.model);
check(wrNow.model === 'interiors-model', 'Anna is on the Interiors model');
check(
  wrNow.claims.join() === (await wrClaimKeys('interiors-model')).join(),
  `the claims Anna's page holds are the Interiors model's, not the Arch model's late ones (${wrNow.claims.join(' ')})`,
);
check(wrNow.links === JSON.stringify(wrInteriorsLinks), "the links Anna's page holds are the Interiors model's");
check(
  wrNow.linked.includes('arch-model') === wrInteriorsLive.includes('arch-model') &&
    wrNow.watching.includes('arch-model') === wrInteriorsLive.includes('arch-model'),
  'and the Arch model is neither held as linked nor watched, unless the Interiors model links it',
);
const wrThird = (await wrReadsSince(wrClaimsReads)).filter((path) => path.includes('/models/interiors-model/warnings'));
check(wrThird.length === 0, `and by now no third read of the Interiors model's warnings has begun (${wrThird.length})`);
await ben.evaluate(() => window.spare.edit('element.release', { element: 'D-101' }));
await ben.waitForFunction(() => window.spare.pending.length === 0);
await anna.unroute(wrUrl);
await anna.unroute('**/models/interiors-model/warnings');
await anna.unroute('**/models/arch-model/claims');
await anna.locator('[data-act="stackmodel"][data-model="arch-model"]').click();
await anna.waitForFunction(() => window.spare.model?.id === 'arch-model');
// Opened to the end: the model is set before its pieces, claims and links load, and only then does
// the warnings tool read, so settled alone would be true before the first read has begun.
await anna.waitForFunction(() => window.spare.warnings !== null && window.spare.warningsSettled(), null, { timeout: 25000 });
check(await wrAgree(), "and back on the Arch model Anna's list is the server's");
// An opening overtaken while it reads its links, and a link added whose links read is overtaken, write
// nothing into what is open after them. A package is opened over each, because a package holds no model:
// its page holds no links, no linked model, no fixed file and watches neither of the two models, so
// anything of the held one that is written shows. Each hold is released in a finally.
const wrHoldLinks = async (model) => {
  let asked = 0;
  let open = () => {};
  const gate = new Promise((done) => {
    open = done;
  });
  const url = `**/models/${model}/links`;
  await anna.route(url, async (route) => {
    if (route.request().method() !== 'GET') return route.continue();
    asked += 1;
    await gate;
    return route.continue();
  });
  return {
    asked: () => asked,
    release: () => open(),
    drop: async () => {
      open();
      await anna.unroute(url);
    },
  };
};
const wrHoldsNothing = async (what) => {
  const held = await anna.evaluate(() => ({
    model: window.spare.model?.id ?? null,
    links: window.spare.links.length,
    linked: [...window.spare.linked.keys()],
    fixed: [...window.spare.fixed.keys()],
    watching: [...window.spare.watching].filter((id) => id === 'arch-model' || id === 'interiors-model'),
  }));
  check(held.model === null, `${what}: a package is open`);
  check(
    held.links === 0 && held.linked.length === 0 && held.fixed.length === 0,
    `${what}: the page holds no links, linked models or fixed files (${JSON.stringify(held)})`,
  );
  check(held.watching.length === 0, `${what}: the page watches neither model (${held.watching.join(' ')})`);
};
// A package open to the end: no model, and its file in (Workshop's state says so once it is), so that
// no read of its own is still to come when a held one is let through.
const wrOpenPackage = async () => {
  await anna.locator('[data-act="stackpackage"]').first().click();
  await anna.waitForFunction(() => window.spare.model === null && window.spare.workshop.state().fixed, null, { timeout: 15000 });
};
// A held links read let through once the package is open: it writes nothing, and nothing more is read
// for it. A fixed link's file read, or a live link's pieces, would show among the reads at once, though
// what it would write comes only later.
const wrLetThrough = async (hold, what) => {
  const reads = await wrReadsNow();
  const before = await wrAnswers('interiors-model/links');
  hold.release();
  await wrAnswered('interiors-model/links', before); // the held answer comes, and what asked for it would go on
  const more = await wrReadsSince(reads);
  check(more.length === 0, `${what}: nothing is read for the held links once they come (${more.join(' ')})`);
  await wrHoldsNothing(what);
};
const wrOpenModel = async (id) => {
  await anna.locator(`[data-act="stackmodel"][data-model="${id}"]`).click();
  await anna.waitForFunction((model) => window.spare.model?.id === model, id);
  await anna.waitForFunction(() => window.spare.warnings !== null && window.spare.warningsSettled(), null, { timeout: 25000 });
};

// A link added to the Interiors model (which makes the live link to the Arch model that the next hold
// needs), its links read held, a package opened before it comes.
await wrOpenModel('interiors-model');
const wrAddHold = await wrHoldLinks('interiors-model');
try {
  await anna.locator('#pal-browser [data-act="stacklink"]').first().click();
  await anna.locator('#dlg-b li', { hasText: 'Arch model: live' }).locator('[data-act="stackpick"]').click();
  await until(async () => wrAddHold.asked(), (n) => n >= 1, 'the links read after the added link is on its way');
  await wrOpenPackage();
  check(wrAddHold.asked() === 1, 'the links read of the Interiors model was still held when the package was opened: the added link was overtaken');
  await wrLetThrough(wrAddHold, 'after a link was added to the Interiors model and a package opened before its links came');
} finally {
  await wrAddHold.drop();
}

// An opening of the Interiors model (which now links the Arch model live), held at its links read,
// overtaken by a package.
const wrOpenHold = await wrHoldLinks('interiors-model');
try {
  await anna.locator('[data-act="stackmodel"][data-model="interiors-model"]').click();
  await until(async () => wrOpenHold.asked(), (n) => n >= 1, 'the Interiors opening asks for its links');
  await wrOpenPackage();
  check(wrOpenHold.asked() === 1, 'the Interiors opening was still waiting for its links when the package was opened: it was overtaken');
  await wrLetThrough(wrOpenHold, 'after the Interiors opening was overtaken at its links read');
} finally {
  await wrOpenHold.drop();
}
await wrOpenModel('arch-model');
check(await wrAgree(), "and back on the Arch model once more Anna's list is the server's");
await wrLimit(20000);
}

