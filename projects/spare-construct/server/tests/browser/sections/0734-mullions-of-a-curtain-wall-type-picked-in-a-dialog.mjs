console.log('\n   Mullions of a curtain wall type, picked in a dialog');
// Covers: app/tools/architecture/curtain-mullions.js app/tools/project/profiles.js
//   server/src/profiles.rs crates/construct-api/src/cloud/curtains.rs crates/construct-curtain/
//   crates/construct-profiles/ crates/construct-regen/src/curtain_corners.rs
// What a curtain wall or sloped glazing type's mullions are made of, picked in a dialog. Anna has a
// box profile and a corner profile, a curtain wall type with no mullions and a curtain wall of it
// on a level of her own (the mullion deck, 95 m up, clear ground whatever the sections before
// drew), and a sloped glazing type with none. The Mullions button stands in the Manage tab's
// Profiles panel whatever order the two tools register in. Her Mullions dialog lists the curtain
// wall type with its six places, each offering none, a rectangle and the model's profiles as the
// server lists them. She picks the box for the vertical lines: the server holds the type with that
// place made from the profile, and both pages build the wall's two box mullions as the server does.
// The corner profile there is refused in the server's words in the type's own part, and the picker
// shows the box again. A rectangle there takes the box's width and depth; she narrows it, moves it
// across the wall and changes its material, each held by the server. Each border is its own: a
// rectangle at the start alone is the server's default mullion there with none at the end; at the
// end too, the two are listed as one pair; the end narrowed, each on its own again; the foot alone
// with none at the head; then none at each again. The sloped glazing type is listed with the same
// six places in a face's words: a rectangle on its eaves alone is held, and a profile there refused
// in the server's words. Ben's dialog follows each change. Only Anna changes anything here.
const muHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await muHome(anna);
await muHome(ben);

// The Mullions button is in the Profiles panel, after the Profiles button, the panel found by its
// ID: the two tools' ribbons give the same panel in either order.
const muRibbon = await anna.evaluate(async () => {
  const { entries } = await import('/core/registry.js');
  const mine = entries('ribbons').filter((entry) => entry.id === 'profiles' || entry.id === 'mullions');
  const built = (order) => {
    const config = { tabs: [{ id: 'man', panels: [] }] };
    for (const entry of order) entry.ribbon(config);
    return config.tabs[0].panels.map((panel) => [panel.id ?? null, panel.label, panel.items.map((item) => item.act)]);
  };
  return [mine.length, built(mine), built([...mine].reverse())];
});
const muPanel = [['profiles', 'Profiles', ['stackprofiles', 'stackmullions']]];
check(
  muRibbon[0] === 2 && JSON.stringify(muRibbon[1]) === JSON.stringify(muPanel) && JSON.stringify(muRibbon[2]) === JSON.stringify(muPanel),
  `the Profiles and Mullions buttons stand in one Profiles panel, found by its ID, in either order the tools register (${JSON.stringify(muRibbon)})`,
);

const muLevel = { level: 'MU-L', name: 'Mullion deck', elevation: '95000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), muLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === muLevel.level), 'the mullion deck level is made');
const muCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
const muShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${muLevel.level}"]`).click();
  await muCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, muLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, muLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await muShowLevel(anna);
await muShowLevel(ben);

// Her profiles, her type with no mullions, a curtain wall of it, and her sloped glazing type.
const muBox = { profile: 'MU-box', name: 'Deck box', shape: { shape: 'box', width: '80 mm', depth: '80 mm', wall: '5 mm' } };
const muCorner = { profile: 'MU-corner', name: 'Deck corner', shape: { shape: 'corner-angle', width: '100 mm', depth: '100 mm', thickness: '10 mm' } };
for (const profile of [muBox, muCorner]) await anna.evaluate((args) => window.spare.edit('profile.create', args), profile);
const muProfiles = await until(
  () => asAnna('profiles'),
  (listing) => [muBox, muCorner].every((made) => listing.profiles.some((p) => p.id === made.profile)),
  'the box and the corner profile are listed',
);
const muType = {
  type: 'MU-type',
  name: 'Picked mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: {},
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), muType);
const muListed = (view) => view.types.find((t) => t.id === muType.type);
const muTypes = await until(() => asAnna('curtain-types'), (view) => muListed(view), 'the curtain wall type with no mullions is listed');
const muGlazing = {
  type: 'MU-glazing',
  name: 'Picked glazing',
  sloped: true,
  spec: {
    vertical: { layout: 'spacing', spacing: '1200 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: {},
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), muGlazing);
const muGlazingListed = (view) => view.types.find((t) => t.id === muGlazing.type)?.glazing ?? null;
await until(() => asAnna('roof-types'), (view) => muGlazingListed(view), 'the sloped glazing type with no mullions is listed');
const muWall = 'MU-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [muWall, muType.type, muLevel.level],
);
const muParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 0]);
// A build of the wall as text: its body and its finest display, each object's keys in order. On
// the default engine the body is the one box round the whole wall, so a mullion's own shape (a
// box's walls or a rectangle, its width, its material) shows in the display only.
const muCanon = (value) =>
  JSON.stringify(value, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : v,
  );
const muServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${muWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? muCanon({ body, display: view.display }) : null;
};
const muPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, muWall);
  return built?.body && built.display ? muCanon(built) : null;
};
// Each page's own build of the wall, its body and its finest display, is the server's, and is not
// `not`: read until it is.
const muBuiltAsServer = async (not, words) => {
  let built = null;
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    let same = false;
    for (let tries = 0; tries < 300 && !same; tries += 1) {
      const here = await muPageBuild(page);
      built = await muServerBuild();
      same = here !== null && here === built && built !== not;
      if (!same) await page.waitForTimeout(200);
    }
    check(same, `${name}'s page builds ${words} as the server does`);
  }
  return built;
};
const muBare = await muBuiltAsServer(null, 'the wall of three panels and no mullions');

// The dialog: the type's six places, each offering none, a rectangle and the model's profiles.
const muSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const muSection = `${manager} section[data-mullion-type="${muType.type}"]`;
const muKey = (what, place, type = muType.type) => `${manager} section[data-mullion-type="${type}"] [data-key="mullion-${what}:${type}:${place}"]`;
const muOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackmullions"]').click();
  await page.waitForSelector(muKey('made', 'border-head'));
};
await muOpenDialog(anna);
await muOpenDialog(ben);
const muPlaces = ['interior-vertical', 'interior-horizontal', 'border-start', 'border-end', 'border-foot', 'border-head'];
const muMade = (page, type = muType.type) =>
  page.evaluate(
    ([places, id, manage]) => places.map((place) => document.querySelector(`${manage} section[data-mullion-type="${id}"] [data-key="mullion-made:${id}:${place}"]`)?.value),
    [muPlaces, type, manager],
  );
check(muSame(await muMade(anna), Array(6).fill('none')), "Anna's Mullions dialog lists her type with its six places, each with no mullion");
const muOffered = await anna.locator(`${muKey('made', 'interior-vertical')} option`).evaluateAll((options) => options.map((o) => [o.value, o.textContent]));
check(
  muSame(
    muOffered,
    [['none', 'None'], ['rectangle', 'A rectangle'], ...muProfiles.profiles.map((p) => [`profile:${p.id}`, `${p.name}${p.corner ? ', for a corner' : ''}`])],
  ) &&
    muOffered.some(([value, words]) => value === 'profile:MU-box' && words === 'Deck box') &&
    muOffered.some(([value, words]) => value === 'profile:MU-corner' && words === 'Deck corner, for a corner'),
  "each place offers none, a rectangle and the model's profiles as the server lists them, a corner profile said to be one",
);

// What the server holds at a place of the type: a pair it lists once stands at both its places.
const muPair = { 'border-start': 'border-vertical', 'border-end': 'border-vertical', 'border-foot': 'border-horizontal', 'border-head': 'border-horizontal' };
const muAt = (mullions, place) => mullions[place] ?? mullions[muPair[place]] ?? null;
const muListedMullions = async () => muListed(await asAnna('curtain-types')).spec.mullions;
const muHeld = async (place) => muAt(await muListedMullions(), place);
const muUntilHeld = (place, ok, label) => until(() => muHeld(place), ok, label);
const muDefault = (place) => muTypes.defaults.map((d) => muAt(d.spec.mullions ?? {}, place)).find((s) => s?.width);
// Anna's page has sent everything and her dialog shows `value` at the place: the listing it
// changes from next is the server's after her last change.
const muSettled = (place, value, what = 'made') =>
  anna.waitForFunction(([field, want]) => document.querySelector(field)?.value === want && window.spare.pending.length === 0, [muKey(what, place), value]);

// The box, picked for the vertical lines.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('profile:MU-box');
const muBoxed = await muUntilHeld('interior-vertical', (held) => held?.profile === 'MU-box', 'the server holds the vertical lines made from the box');
check(
  muSame(muBoxed, { profile: 'MU-box', offset: '0 mm', material: muDefault('interior-vertical').material }),
  "Anna picks the box for the vertical lines: the server holds that place made from it, of the default mullion's material",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 2]);
const muWithBoxes = await muBuiltAsServer(muBare, 'the wall again, with a box mullion on each of its two lines,');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction((made) => document.querySelector(made)?.value === 'profile:MU-box', muKey('made', 'interior-vertical'));
  const shown = await page.evaluate(
    (section) => {
      const root = document.querySelector(`${section} table[data-mullion-place="interior-vertical"]`);
      return { box: root.querySelector('[data-mullion-box]')?.textContent, path: root.querySelector('[data-mullion-drawing] svg path')?.getAttribute('d') };
    },
    muSection,
  );
  const outline = muProfiles.profiles.find((p) => p.id === 'MU-box').outline;
  check(
    shown.box === '80 mm by 80 mm' && shown.path === outline.map((ring) => `M${ring.map(([u, v]) => `${u} ${-v}`).join('L')}Z`).join(''),
    `${name}'s dialog shows the place made from the box, with its box and a drawing of its outline`,
  );
}

// The corner profile there: refused in the server's words, and the picker shows the box again.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('profile:MU-corner');
await anna.waitForSelector(`${muSection} [data-problem="mullion-edit"]`);
const muRefusal = await anna.locator(`${muSection} [data-problem="mullion-edit"]`).textContent();
check(
  /is a corner profile: it stands where a curtain wall ends, on its start border or its end border mullions/.test(muRefusal) &&
    muSame(await muHeld('interior-vertical'), muBoxed),
  "the corner profile on the vertical lines is refused in the server's words, in the type's own part, and the type is as it was",
);
await muSettled('interior-vertical', 'profile:MU-box');
pass('and the picker shows the box again');

// A rectangle there: the box's width and depth.
await anna.locator(muKey('made', 'interior-vertical')).selectOption('rectangle');
const muRect = await muUntilHeld('interior-vertical', (held) => held?.width, 'the server holds the vertical lines as a rectangle');
check(
  muSame(muRect, { width: '80 mm', depth: '80 mm', offset: '0 mm', material: muBoxed.material }),
  "a rectangle there takes the box's width and depth, its offset and material kept",
);
const muRectBuilt = await muBuiltAsServer(muWithBoxes, 'the wall again, with a rectangle on each line,');

// Its width, its offset and its material, each changed in its field.
await anna.waitForSelector(muKey('width', 'interior-vertical'));
await anna.locator(muKey('width', 'interior-vertical')).fill('50 mm');
await anna.locator(muKey('width', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.width === '50 mm' && held.depth === '80 mm', 'the server holds the rectangle 50 mm wide');
await muSettled('interior-vertical', '50 mm', 'width');
await anna.locator(muKey('offset', 'interior-vertical')).fill('20 mm');
await anna.locator(muKey('offset', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.offset === '20 mm' && held.width === '50 mm', 'the server holds the rectangle 20 mm across the wall');
const muOther = muTypes.materials.find((mat) => mat.id !== muBoxed.material).id;
await muSettled('interior-vertical', '20 mm', 'offset');
await anna.locator(muKey('material', 'interior-vertical')).selectOption(muOther);
const muChanged = await muUntilHeld('interior-vertical', (held) => held?.material === muOther, 'the server holds the rectangle of the other material');
check(
  muSame(muChanged, { width: '50 mm', depth: '80 mm', offset: '20 mm', material: muOther }),
  'Anna narrows it to 50 mm, moves it 20 mm across the wall and changes its material: the server holds each, the rest as it was',
);
await ben.waitForFunction(
  ([width, offset, material, other]) =>
    document.querySelector(width)?.value === '50 mm' && document.querySelector(offset)?.value === '20 mm' && document.querySelector(material)?.value === other,
  [muKey('width', 'interior-vertical'), muKey('offset', 'interior-vertical'), muKey('material', 'interior-vertical'), muOther],
);
pass("Ben's dialog shows the rectangle as she left it");
const muNarrow = await muBuiltAsServer(muRectBuilt, 'the wall again, with its narrower rectangles moved across it,');
await muSettled('interior-vertical', muOther, 'material');

// An answer that comes back after a newer one is not kept: Anna's dialog reads the types again after
// each change, and the read her 30 mm offset asks for is held until the one her 40 mm offset asks
// for has come and been drawn. The dialog then holds the 40 mm it was last told, as it would if the
// reads came in order (core/dialogs.js, loadManage; a page loaded afresh reads the catalog first, so
// its first read came back last, and the dialog showed a listing from before Anna's change).
let muRelease = () => {};
const muGate = new Promise((done) => {
  muRelease = done;
});
let muHeldRead = null;
let muArmed = true;
const muHold = async (route) => {
  if (!muArmed || route.request().method() !== 'GET') return route.fallback();
  muArmed = false;
  const response = await route.fetch();
  muHeldRead = new Promise((done) => {
    muGate.then(() => route.fulfill({ response }).then(done, done));
  });
};
await anna.route(/\/curtain-types(\?|$)/, muHold);
const muOffsetHeld = async () =>
  anna.evaluate(
    ([type, place, pair]) => {
      const listed = window.spare.manage?.data?.types?.types?.find((t) => t.id === type);
      const mullions = listed?.spec?.mullions ?? {};
      return (mullions[place] ?? mullions[pair] ?? null)?.offset ?? null;
    },
    [muType.type, 'interior-vertical', muPair['interior-vertical'] ?? 'interior-vertical'],
  );
await anna.locator(muKey('offset', 'interior-vertical')).fill('30 mm');
await anna.locator(muKey('offset', 'interior-vertical')).press('Enter');
await until(async () => !muArmed, (held) => held, "Anna's dialog asks for the types after her 30 mm offset, and that read is held");
await muUntilHeld('interior-vertical', (held) => held?.offset === '30 mm', 'the server holds the 30 mm offset');
await anna.locator(muKey('offset', 'interior-vertical')).fill('40 mm');
await anna.locator(muKey('offset', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.offset === '40 mm', 'the server holds the 40 mm offset');
await until(muOffsetHeld, (offset) => offset === '40 mm', "Anna's dialog has the 40 mm offset from its newer read");
muRelease();
await muHeldRead;
await anna.unroute(/\/curtain-types(\?|$)/, muHold);
await anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
const muAfterOld = await muOffsetHeld();
check(
  muAfterOld === '40 mm',
  `the read held since her 30 mm offset, let through after the newer one, leaves Anna's dialog at 40 mm (${muAfterOld})`,
);
// Back to the 20 mm the steps after this one start from.
await anna.locator(muKey('offset', 'interior-vertical')).fill('20 mm');
await anna.locator(muKey('offset', 'interior-vertical')).press('Enter');
await muUntilHeld('interior-vertical', (held) => held?.offset === '20 mm', 'the server holds the 20 mm offset again');
await muSettled('interior-vertical', '20 mm', 'offset');

// Each border is its own. A rectangle at the start alone, where nothing stood: the server's default
// mullion for that place, and none at the end.
const muEndDefault = muDefault('border-start');
const muDefaultRect = muEndDefault && { width: muEndDefault.width, depth: muEndDefault.depth, offset: '0 mm', material: muEndDefault.material };
await anna.locator(muKey('made', 'border-start')).selectOption('rectangle');
await muUntilHeld('border-start', (held) => held?.width, 'the server holds a rectangle at the start');
const muStartOnly = await muListedMullions();
check(
  muDefaultRect && muSame(muStartOnly['border-start'], muDefaultRect) && !('border-end' in muStartOnly) && !('border-vertical' in muStartOnly),
  "a rectangle at the start, where nothing stood, is the server's default mullion there, listed at the start alone, with none at the end",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 3]);
const muStarted = await muBuiltAsServer(muNarrow, 'the wall again, with a mullion at its start and none at its end,');
await muSettled('border-start', 'rectangle');
check(muSame(await muMade(anna), ['rectangle', 'none', 'rectangle', 'none', 'none', 'none']), "Anna's dialog shows the start's rectangle and nothing at the end");

// A rectangle at the end too: the two alike, listed as one pair.
await anna.locator(muKey('made', 'border-end')).selectOption('rectangle');
await until(muListedMullions, (m) => m['border-vertical'], 'the server lists the two ends as one pair');
const muBothEnds = await muListedMullions();
check(
  muSame(muBothEnds['border-vertical'], muDefaultRect) && !('border-start' in muBothEnds) && !('border-end' in muBothEnds),
  'a rectangle at the end too: the two ends alike, the server lists them as one pair',
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 4]);
const muFramed = await muBuiltAsServer(muStarted, 'the wall again, with a mullion at each end,');
await muSettled('border-end', 'rectangle');

// The end narrowed: each on its own again, the start as it was.
await anna.waitForSelector(muKey('width', 'border-end'));
await anna.locator(muKey('width', 'border-end')).fill('40 mm');
await anna.locator(muKey('width', 'border-end')).press('Enter');
await until(muListedMullions, (m) => m['border-end']?.width === '40 mm', 'the server holds the end 40 mm wide');
const muNarrowEnd = await muListedMullions();
check(
  muSame(muNarrowEnd['border-start'], muDefaultRect) && muSame(muNarrowEnd['border-end'], { ...muDefaultRect, width: '40 mm' }) && !('border-vertical' in muNarrowEnd),
  'Anna narrows the end to 40 mm: the server holds each end on its own, the start as it was',
);
await ben.waitForFunction(
  ([start, end, was]) => document.querySelector(start)?.value === was && document.querySelector(end)?.value === '40 mm',
  [muKey('width', 'border-start'), muKey('width', 'border-end'), muDefaultRect.width],
);
pass("Ben's dialog shows the start's width as it was and the end's 40 mm");
const muEnds = await muBuiltAsServer(muFramed, 'the wall again, with its narrower end mullion,');
await muSettled('border-end', '40 mm', 'width');

// A rectangle at the foot alone: none at the head.
await anna.locator(muKey('made', 'border-foot')).selectOption('rectangle');
await until(muListedMullions, (m) => m['border-foot']?.width, 'the server holds a rectangle at the foot');
const muFooted = await muListedMullions();
check(
  muSame(muFooted['border-foot'], { width: muDefault('border-foot').width, depth: muDefault('border-foot').depth, offset: '0 mm', material: muDefault('border-foot').material }) &&
    !('border-head' in muFooted) &&
    !('border-horizontal' in muFooted),
  "a rectangle at the foot alone is the server's default there, with none at the head",
);
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 7]);
const muFoot = await muBuiltAsServer(muEnds, 'the wall again, with a mullion along its foot under each panel and none at its head,');
await muSettled('border-foot', 'rectangle');

// None at the start, the end and the foot: taken away again, one at a time.
for (const place of ['border-start', 'border-end', 'border-foot']) {
  await anna.locator(muKey('made', place)).selectOption('none');
  await muUntilHeld(place, (held) => held === null, `the server holds no mullion at the ${place.slice('border-'.length)}`);
  await muSettled(place, 'none');
}
for (const page of [anna, ben]) await page.waitForFunction(muParts, [muWall, 3, 2]);
await muBuiltAsServer(muFoot, 'the wall again, with no border mullion,');
await ben.waitForFunction(
  (fields) => fields.every((field) => document.querySelector(field)?.value === 'none'),
  ['border-start', 'border-end', 'border-foot', 'border-head'].map((place) => muKey('made', place)),
);
pass("none at the start, the end and the foot takes each away again: the server holds none there, and Ben's dialog shows none");
check(muSame(await muMade(anna), ['rectangle', 'none', 'none', 'none', 'none', 'none']), "Anna's dialog shows the type as the server holds it: a rectangle on the vertical lines and nothing else");

// The sloped glazing type: the same six places, in a face's words.
const muGlazingSection = `${manager} section[data-mullion-type="${muGlazing.type}"][data-mullion-kind="glazing"]`;
await anna.waitForSelector(muGlazingSection);
const muGlazingWords = await anna.locator(`${muGlazingSection} .lbl`).allTextContents();
check(
  muSame(await muMade(anna, muGlazing.type), Array(6).fill('none')) &&
    muSame(muGlazingWords, ['On the bars up the slope', 'On the transoms along the slope', "On a verge at the eaves' start", "On a verge at the eaves' end", 'On the eaves', 'On the ridge, the hips and any other edge']),
  "the sloped glazing type is listed with the same six places, in a face's words, each with no mullion",
);
const muGlazingHeld = async () => (await asAnna('roof-types')).types.find((t) => t.id === muGlazing.type).glazing.mullions;
await anna.locator(muKey('made', 'border-foot', muGlazing.type)).selectOption('rectangle');
await until(muGlazingHeld, (m) => m['border-foot']?.width, 'the server holds a rectangle on the glazing\'s eaves');
const muEaves = await muGlazingHeld();
check(
  muSame(muEaves['border-foot'], { width: muDefault('border-foot').width, depth: muDefault('border-foot').depth, offset: '0 mm', material: muDefault('border-foot').material }) &&
    !('border-head' in muEaves),
  "a rectangle on the sloped glazing type's eaves alone: the server holds it there and none on its ridge and hips",
);
await ben.waitForFunction((made) => document.querySelector(made)?.value === 'rectangle', muKey('made', 'border-foot', muGlazing.type));
pass("Ben's dialog shows the glazing's eaves made of a rectangle");
await anna.waitForFunction(
  (made) => document.querySelector(made)?.value === 'rectangle' && window.spare.pending.length === 0,
  muKey('made', 'border-foot', muGlazing.type),
);
await anna.locator(muKey('made', 'border-foot', muGlazing.type)).selectOption('profile:MU-box');
await anna.waitForSelector(`${muGlazingSection} [data-problem="mullion-edit"]`);
const muGlazingRefusal = await anna.locator(`${muGlazingSection} [data-problem="mullion-edit"]`).textContent();
check(
  /take rectangular mullions for now/.test(muGlazingRefusal) && muSame(await muGlazingHeld(), muEaves),
  "the box on the glazing's eaves is refused in the server's words, in the type's own part, and the type is as it was",
);
await shot(anna, 'anna-mullions');
await muCloseDialog(anna);
await muCloseDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the mullions, matches the server's`);
}
