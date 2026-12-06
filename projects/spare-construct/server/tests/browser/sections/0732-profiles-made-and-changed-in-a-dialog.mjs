console.log('\n   Profiles, made and changed in a dialog');
// Covers: app/tools/project/profiles.js app/tools/project/profile-outline.js server/src/profiles.rs
//   crates/construct-profiles/ crates/construct-api/src/cloud/profiles.rs crates/construct-curtain/
//   crates/construct-api/src/cloud/curtains.rs crates/construct-regen/src/curtain_corners.rs
// The model's profiles, in a dialog. The server lists the kinds of profile, each with its sizes,
// and Anna's Manage, Profiles dialog offers a new profile of each kind the server lists, with a
// field for each size the server names that is a length. A tee whose flange is as deep as the tee is refused
// in the server's words under the form and nothing is made; with its depth put right the tee is
// made, the server lists it, and both dialogs show it with a drawing of the outline the server
// gave, what it is and its sizes. Anna makes a curtain wall type whose mullions are made from the
// tee and draws a curtain wall of it on a level of her own (the profile deck, 90 m up, so its plan
// is clear ground whatever the sections before drew): both pages build its two tees and three
// panels as the server does, and both dialogs say the type's mullions are made from the tee. She
// changes the tee's depth in the dialog: the server lists the new depth, Ben's dialog shows it and
// that Anna is working on the tee, its fields closed to him, and both pages build the wall again
// as the server now does. She lets go; Ben renames the tee, and his undo takes the name back, in
// both dialogs. Anna copies the tee and changes the copy to a rectangle, its width and depth
// carried over. Taking the tee out asks for a profile in its place: with the copy there, the
// server takes the tee out and makes the type's mullions from the copy, and both pages build the
// wall again; her undo puts the tee and the type back. Each kind is shown by its own name.
const pfHome = async (page) => {
  await page.click('#b-disc');
  await page.click('#disc-menu [data-a="architecture"]');
  await page.waitForSelector('#pv-canvas svg');
};
await pfHome(anna);
await pfHome(ben);
const pfLevel = { level: 'PF-L', name: 'Profile deck', elevation: '90000 mm' };
await anna.evaluate((args) => window.spare.edit('level.create', args), pfLevel);
await until(() => asAnna('levels'), (all) => all.some((l) => l.id === pfLevel.level), 'the profile deck level is made');
const pfCloseDialog = async (page) => {
  await page.locator('#dlg .dlg-f [data-act="dgclose"]').click();
  await page.waitForSelector('#dlg', { state: 'hidden' });
};
// A page shows the profile deck's plan from the levels dialog.
const pfShowLevel = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stacklevels"]').click();
  await page.locator(`${manager} [data-key="level-show:${pfLevel.level}"]`).click();
  await pfCloseDialog(page);
  await page.waitForFunction((name) => document.getElementById('h-view').textContent === `${name} plan`, pfLevel.name);
  await page.waitForFunction((want) => window.spare.level === want && window.spare.pending.length === 0, pfLevel.level);
  await page.waitForSelector('#pv-canvas svg');
};
await pfShowLevel(anna);
await pfShowLevel(ben);

// The kinds, from the server.
const pfListing = () => asAnna('profiles');
const pfBefore = await pfListing();
const pfSame = (a, b) => JSON.stringify(a) === JSON.stringify(b);
check(
  pfBefore.kinds.length === 11 &&
    pfSame(pfBefore.kinds.find((k) => k.shape === 'tee')?.sizes, ['width', 'depth', 'flange', 'web'].map((name) => ({ name, holds: 'length' }))) &&
    pfSame(pfBefore.kinds.find((k) => k.shape === 'own')?.sizes, [{ name: 'outline', holds: 'corners' }]),
  "the server lists the eleven kinds of profile, each with its sizes: a tee's width, depth, flange and web are lengths, a person's own outline is corners",
);
const pfKinds = pfBefore.kinds.map((k) => k.shape);

// The dialog's form offers those kinds, and a field for each size of the one chosen.
const pfOpenDialog = async (page) => {
  await page.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).click();
  await page.locator('#ribbon [data-act="stackprofiles"]').click();
  await page.waitForSelector(`${manager} [data-key="new-profile-kind"]`);
};
const pfField = (key) => anna.locator(`${manager} [data-key="${key}"]`);
await pfOpenDialog(anna);
if (pfBefore.profiles.length === 0) {
  check((await anna.locator(`${manager} [data-profiles="none"]`).count()) === 1, 'the Profiles dialog says the model has no profiles yet');
}
const pfOffered = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.value));
check(
  pfSame(pfOffered, pfKinds) && pfOffered.length === 11 && pfOffered.includes('own'),
  "its form offers the server's eleven kinds, in the server's order, a person's own outline among them (it is drawn on a sheet)",
);
const pfOfferedWords = await anna.locator(`${manager} [data-key="new-profile-kind"] option`).evaluateAll((options) => options.map((o) => o.textContent));
check(
  pfSame(pfOfferedWords, pfKinds.map((word) => pfBefore.kinds.find((k) => k.shape === word).name)) && pfOfferedWords.includes('I section') && pfOfferedWords.includes('Corner angle'),
  "each kind is offered by the name the server gives it, as a person reads it (I section, Corner angle)",
);
await pfField('new-profile-kind').selectOption('tee');
await anna.waitForSelector(`${manager} [data-key="new-profile-size:web"]`);
const pfSizes = await anna.locator(`${manager} [data-new-profile-size]`).evaluateAll((fields) => fields.map((f) => f.dataset.newProfileSize));
check(pfSame(pfSizes, ['width', 'depth', 'flange', 'web']), 'choosing the tee shows a field for each size the server names for it, in its order');

// A tee whose flange is as deep as the tee: refused in the server's words, nothing made.
await pfField('new-profile-name').fill('Deck tee');
for (const [size, value] of [['width', '60 mm'], ['depth', '10 mm'], ['flange', '10 mm'], ['web', '8 mm']]) {
  await pfField(`new-profile-size:${size}`).fill(value);
}
await pfField('new-profile-make').click();
await anna.waitForSelector(`${manager} [data-problem="new-profile"]`);
const pfRefusal = await anna.locator(`${manager} [data-problem="new-profile"]`).textContent();
check(
  /the flange must be thinner than the tee is deep/.test(pfRefusal) && (await pfListing()).profiles.length === pfBefore.profiles.length,
  "a tee whose flange is as deep as the tee is refused in the server's words under the form, and nothing is made",
);
check((await pfField('new-profile-size:width').inputValue()) === '60 mm', 'what she typed stays in the form');

// Its depth put right, with Enter in the field: made.
await pfField('new-profile-size:depth').fill('120 mm');
await pfField('new-profile-size:depth').press('Enter');
const pfOf = (listing) => listing.profiles.find((p) => p.name === 'Deck tee');
const pfTee = pfOf(await until(pfListing, (listing) => pfOf(listing), 'the server lists the tee'));
check(
  pfSame(pfTee.shape, { shape: 'tee', width: '60 mm', depth: '120 mm', flange: '10 mm', web: '8 mm' }) &&
    pfTee.width === '60 mm' &&
    pfTee.depth === '120 mm' &&
    pfTee.corner === false &&
    pfTee.outline.length === 1 &&
    pfTee.outline[0].length === 8,
  'the server lists the tee with its sizes as typed, its box 60 mm by 120 mm and its outline of eight corners',
);
const pfSection = `${manager} section[data-profile="${pfTee.id}"]`;
const pfSize = (name) => `${pfSection} [data-key="profile-size:${pfTee.id}:${name}"]`;
// What a dialog shows of the tee: its name, what it is, its sizes and the path its drawing draws.
const pfShown = (page) =>
  page.evaluate(
    ([section, id]) => {
      const root = document.querySelector(section);
      const value = (key) => root.querySelector(`[data-key="${key}"]`)?.value;
      return {
        name: value(`profile-name:${id}`),
        summary: root.querySelector('[data-profile-summary]')?.textContent,
        sizes: ['width', 'depth', 'flange', 'web'].map((size) => value(`profile-size:${id}:${size}`)),
        path: root.querySelector('[data-profile-drawing] svg path')?.getAttribute('d'),
      };
    },
    [pfSection, pfTee.id],
  );
const pfPath = (profile) => profile.outline.map((ring) => `M${ring.map(([u, v]) => `${u} ${-v}`).join('L')}Z`).join('');
await pfOpenDialog(ben);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(pfSize('web'));
  const shown = await pfShown(page);
  check(
    shown.name === 'Deck tee' && shown.summary === 'Tee, 60 mm by 120 mm' && pfSame(shown.sizes, ['60 mm', '120 mm', '10 mm', '8 mm']),
    `${name}'s dialog shows the tee: its name, what it is and its four sizes`,
  );
  check(shown.path === pfPath(pfTee), "and draws the outline the server gave, corner for corner");
}
check(
  (await pfField('new-profile-name').inputValue()) === '' && (await pfField('new-profile-size:depth').inputValue()) === '',
  "Anna's form is empty again for the next profile",
);
await shot(anna, 'anna-profiles');

// A curtain wall type whose mullions are made from the tee, and a curtain wall of it on the deck.
await pfCloseDialog(anna);
const pfType = {
  type: 'PF-type',
  name: 'Tee mullions',
  spec: {
    vertical: { layout: 'spacing', spacing: '1000 mm' },
    horizontal: { layout: 'none' },
    panel: { kind: 'glazed', thickness: '24 mm', material: 'glass-plate' },
    mullions: { 'interior-vertical': { profile: pfTee.id, material: 'timber-douglas-fir' } },
  },
};
await anna.evaluate((args) => window.spare.edit('curtain.type.create', args), pfType);
await until(() => asAnna('curtain-types'), (view) => view.types.some((t) => t.id === pfType.type), 'the curtain wall type made from the tee is listed');
const pfWall = 'PF-wall';
await anna.evaluate(
  ([element, type, level]) =>
    window.spare.edit('curtain.draw', { element, type, level, start: ['2000 mm', '2000 mm'], end: ['5000 mm', '2000 mm'], height: '3000 mm' }),
  [pfWall, pfType.type, pfLevel.level],
);
const pfParts = ([id, panels, mullions]) => {
  const parts = window.spare.elements.get(id)?.shape?.displays?.[0]?.parts ?? [];
  return parts.filter((p) => p.function === 'panel.glazed').length === panels && parts.filter((p) => p.function === 'mullion').length === mullions;
};
for (const page of [anna, ben]) await page.waitForFunction(pfParts, [pfWall, 3, 2]);
pass('Anna draws a curtain wall 3 m long whose type has a tee on each line 1 m apart: both pages build its three panels and two tees');
// A build of the wall as text: its body and its finest display, each object's keys in order. On
// the default engine the body is the one box round the whole wall, so a mullion's own shape (a
// tee or a rectangle as deep) shows in the display only.
const pfCanon = (value) =>
  JSON.stringify(value, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : v,
  );
const pfServerBuild = async () => {
  const view = await anna.evaluate((url) => fetch(url).then((r) => (r.ok ? r.json() : null)), `${model}/shape/${pfWall}?lod=0`);
  const body = view?.built?.result?.shape?.body;
  return body && view.display ? pfCanon({ body, display: view.display }) : null;
};
const pfPageBuild = async (page) => {
  const built = await page.evaluate((id) => {
    const shape = window.spare.elements.get(id)?.shape;
    return shape ? { body: shape.body, display: shape.displays?.find((d) => d.lod === 0) ?? null } : null;
  }, pfWall);
  return built?.body && built.display ? pfCanon(built) : null;
};
// Each page's own build of the wall, its body and its finest display, is the server's, and is not
// `not`: read until it is.
const pfBuiltAsServer = async (not, words) => {
  let built = null;
  for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
    let same = false;
    for (let tries = 0; tries < 300 && !same; tries += 1) {
      const here = await pfPageBuild(page);
      built = await pfServerBuild();
      same = here !== null && here === built && built !== not;
      if (!same) await page.waitForTimeout(200);
    }
    check(same, `${name}'s page builds ${words} as the server does`);
  }
  return built;
};
const pfFirstBody = await pfBuiltAsServer(null, 'the wall with its tees 120 mm deep');

// What is made from the tee, in both dialogs.
const pfUsed = `${pfSection} [data-profile-used] li`;
const pfTypeUse = 'The curtain wall type Tee mullions: its interior vertical mullions';
await pfOpenDialog(anna);
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(([used, words]) => [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === words, [pfUsed, pfTypeUse]);
  pass(`${name}'s dialog says what is made from the tee: the type's interior vertical mullions`);
}

// The tee's depth, changed in the dialog: the wall is built again from it, in both pages, and
// Ben's dialog shows that Anna is working on the tee.
await anna.waitForSelector(pfSize('depth'));
await anna.locator(pfSize('depth')).fill('160 mm');
await anna.locator(pfSize('depth')).press('Enter');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.depth === '160 mm', 'the server lists the tee 160 mm deep');
const pfDeeper = (await pfListing()).profiles.find((p) => p.id === pfTee.id);
check(pfDeeper.shape.depth === '160 mm' && pfDeeper.shape.width === '60 mm' && pfDeeper.shape.web === '8 mm', 'Anna changes its depth to 160 mm in the dialog: the server holds it, its other sizes as they were');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForFunction(
    ([field, summary]) => document.querySelector(field)?.value === '160 mm' && document.querySelector(summary)?.textContent === 'Tee, 60 mm by 160 mm',
    [pfSize('depth'), `${pfSection} [data-profile-summary]`],
  );
  check((await pfShown(page)).path === pfPath(pfDeeper), `${name}'s dialog shows the tee 160 mm deep and draws its new outline`);
}
const pfSecondBody = await pfBuiltAsServer(pfFirstBody, 'the wall again, with its tees 160 mm deep,');
await ben.waitForFunction(
  ([section, depth]) => document.querySelector(`${section} [data-profile-held]`)?.textContent === 'Anna is working on this.' && document.querySelector(depth)?.disabled === true,
  [pfSection, pfSize('depth')],
);
pass("Ben's dialog says Anna is working on the tee, and its fields are closed to him");
await anna.waitForSelector(`${pfSection} [data-profile-mine]`);
pass("Anna's says she is working on it, and offers to let go");

// She lets go: Ben renames it, and his undo takes the name back.
await anna.locator(`${pfSection} [data-key="profile-letgo:${pfTee.id}"]`).click();
await ben.waitForFunction(
  ([section, name]) => !document.querySelector(`${section} [data-profile-held]`) && document.querySelector(name)?.disabled === false,
  [pfSection, `${pfSection} [data-key="profile-name:${pfTee.id}"]`],
);
await anna.waitForFunction((section) => !document.querySelector(`${section} [data-profile-mine]`), pfSection);
pass("Anna lets go of the tee: Ben's dialog no longer says she is working on it, and its fields are open to him");
await ben.locator(`${pfSection} [data-key="profile-name:${pfTee.id}"]`).fill('Deck tee 160');
await ben.locator(`${pfSection} [data-key="profile-name:${pfTee.id}"]`).press('Enter');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.name === 'Deck tee 160', 'the server lists the tee by its new name');
await anna.waitForFunction(([section, id]) => document.querySelector(`${section} [data-key="profile-name:${id}"]`)?.value === 'Deck tee 160', [pfSection, pfTee.id]);
pass("Ben renames it in his dialog: the server and Anna's dialog show the new name");
await pfCloseDialog(ben);
await ben.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.name === 'Deck tee', 'the undo gives the tee its first name back');
await anna.waitForFunction(([section, id]) => document.querySelector(`${section} [data-key="profile-name:${id}"]`)?.value === 'Deck tee', [pfSection, pfTee.id]);
pass("Ben's undo takes the new name back: the server and Anna's dialog show the first");
await pfOpenDialog(ben);
await ben.locator(`${pfSection} [data-key="profile-letgo:${pfTee.id}"]`).click();
await anna.waitForFunction(([section, name]) => !document.querySelector(`${section} [data-profile-held]`) && document.querySelector(name)?.disabled === false, [pfSection, `${pfSection} [data-key="profile-name:${pfTee.id}"]`]);
pass('and he lets go of it, so it is open to Anna again');

// A copy of the tee, changed to a rectangle with its width and depth carried over.
await anna.locator(`${pfSection} [data-key="profile-copy:${pfTee.id}"]`).click();
const pfCopyOf = (listing) => listing.profiles.find((p) => p.name === 'Deck tee copy');
const pfCopy = pfCopyOf(await until(pfListing, (listing) => pfCopyOf(listing), 'the server lists the copy'));
check(pfCopy.id !== pfTee.id && pfSame(pfCopy.shape, pfDeeper.shape) && pfCopy.used.length === 0, 'Anna copies the tee: the server lists "Deck tee copy" of the same shape, nothing made from it');
const pfCopySection = `${manager} section[data-profile="${pfCopy.id}"]`;
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  await page.waitForSelector(`${pfCopySection} [data-profile-used="none"]`);
  pass(`${name}'s dialog lists the copy, with nothing made from it yet`);
}
await anna.locator(`${pfCopySection} [data-key="profile-kind:${pfCopy.id}"]`).selectOption('rectangle');
await anna.waitForSelector(`${pfCopySection} [data-key="profile-rekind-size:${pfCopy.id}:depth"]`);
const pfCarried = await anna.evaluate(
  ([section, id]) => ['width', 'depth'].map((size) => document.querySelector(`${section} [data-key="profile-rekind-size:${id}:${size}"]`)?.value),
  [pfCopySection, pfCopy.id],
);
check(pfSame(pfCarried, ['60 mm', '160 mm']) && pfSame((await pfListing()).profiles.find((p) => p.id === pfCopy.id).shape, pfDeeper.shape), "picking a rectangle drafts its width and depth, carried over from the tee's, and sends nothing yet");
await anna.locator(`${pfCopySection} [data-key="profile-rekind:${pfCopy.id}"]`).click();
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfCopy.id)?.shape.shape === 'rectangle', 'the server lists the copy as a rectangle');
check(
  pfSame((await pfListing()).profiles.find((p) => p.id === pfCopy.id).shape, { shape: 'rectangle', width: '60 mm', depth: '160 mm' }),
  'Anna changes it to a rectangle: the server holds a rectangle 60 mm by 160 mm',
);
await ben.waitForFunction((summary) => document.querySelector(summary)?.textContent === 'Rectangle, 60 mm by 160 mm', `${pfCopySection} [data-profile-summary]`);
pass("Ben's dialog shows the copy as a rectangle");

// The tee taken out with the copy in its place: the type is made from the copy, in one entry.
await anna.locator(`${pfSection} [data-key="profile-delete:${pfTee.id}"]`).click();
await anna.waitForSelector(`${pfSection} [data-profile-instead]`);
check((await pfListing()).profiles.some((p) => p.id === pfTee.id), 'deleting the tee, which a type is made from, asks for a profile in its place and sends nothing yet');
await anna.locator(`${pfSection} [data-key="profile-instead:${pfTee.id}"]`).selectOption(pfCopy.id);
await anna.locator(`${pfSection} [data-key="profile-delete-instead:${pfTee.id}"]`).click();
const pfAfter = await until(pfListing, (listing) => !listing.profiles.some((p) => p.id === pfTee.id), 'the server takes the tee out');
check(pfSame(pfAfter.profiles.find((p) => p.id === pfCopy.id).used, [pfTypeUse]), "with the copy in its place: the server takes the tee out and makes the type's mullions from the copy");
await ben.waitForFunction(([section, used, words]) => !document.querySelector(section) && [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === words, [pfSection, `${pfCopySection} [data-profile-used] li`, pfTypeUse]);
pass("Ben's dialog no longer lists the tee, and says the type is made from the copy");
const pfRectBody = await pfBuiltAsServer(pfSecondBody, 'the wall again, with rectangles where the tees stood,');

// Her undo puts the tee and the type back.
await pfCloseDialog(anna);
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await until(pfListing, (listing) => listing.profiles.find((p) => p.id === pfTee.id)?.used.join('|') === pfTypeUse, 'the undo puts the tee back, the type made from it');
await ben.waitForFunction((used) => [...document.querySelectorAll(used)].map((li) => li.textContent).join('|') === 'The curtain wall type Tee mullions: its interior vertical mullions', pfUsed);
pass("Anna's undo puts the tee back and the type made from it: the server and Ben's dialog show it");
await pfCloseDialog(ben);
check((await pfBuiltAsServer(pfRectBody, 'the wall again, with its tees,')) === pfSecondBody, 'the wall is as it was built for the deeper tee');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  check(await page.evaluate((id) => !window.spare.elements.has(id), pfTee.id), `${name}'s page holds the profile as no element of the plan`);
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after the profiles, matches the server's`);
}
