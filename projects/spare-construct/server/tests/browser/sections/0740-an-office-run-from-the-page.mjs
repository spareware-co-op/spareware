console.log('\n   An office run from the page');
// Covers: app/tools/office/ server/src/administration.rs server/src/local_accounts.rs
//   app/core/frame.js app/core/registry.js app/core/hub.js app/core/browser.js app/core/dialogs.js
//   server/src/seed.rs server/scripts/browser-administrator.sh
// Ada keeps the office's directory: an administrator in no hub, made as a new server's first one
// is, by the operator's account command (scripts/browser-administrator.sh); the seed keeps no
// administrator. Her page opens to say she is in no hub and what to do next, and offers her the
// Office tab, which Anna, a member, doesn't have. Under Accounts she sees everyone, herself as
// "You", and no passwords, as this server signs people in through its provider; she makes Eve an
// administrator and then a member again. Under Hubs and projects a double click on Add hub adds
// one hub. She adds herself to it as External, and her page opens it, though it is no home of
// hers. The list she chose from falls back to someone it still offers, whom Add then adds; a list
// with no one chosen sends nothing and says so. When her page can't read her hubs again after she
// adds a project, the screen says so and still shows the project; she puts herself on it, and her
// page opens it. A team with no name is refused beside its form in the server's words; one named
// is added, with her on it. Her page, loaded again, opens her hub and project, and Your account
// offers her no password to change.
const ofContext = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const ada = await ofContext.newPage();
ada.on('pageerror', (e) => {
  console.error(`Ada's page: ${e}`);
  process.exit(1);
});
await ada.goto(`${base}/auth/login?hint=ada@example.test`);
await ada.waitForSelector('html[data-stack="ready"]');
await ada.waitForSelector('#browser [data-no-hub]');
// Her ID is the one the account command made her.
const ofAda = await ada.evaluate(() => window.spare.me.person.id);
check(
  (await ada.textContent('#browser [data-no-hub]')) === 'You are in no hub yet. As an administrator, you can add a hub and yourself to it.',
  'Ada, an administrator in no hub, is told so and what to do next',
);
check((await anna.locator('#ribbon [role="tab"]', { hasText: 'Office' }).count()) === 0, 'Anna, a member, has no Office tab');

await ada.locator('#ribbon [role="tab"]', { hasText: 'Office' }).click();
await ada.click('#ribbon [data-act="stackaccounts"]');
await ada.waitForSelector('#stack-office table.stack-accounts');
const ofRow = (id) => ada.locator(`#stack-office tr[data-account="${id}"]`);
check(
  (await ofRow(ofAda).textContent()).includes('You') && (await ofRow(ofAda).locator('[data-act]').count()) === 0,
  'Accounts shows Ada as "You", with nothing of her own to change',
);
let ofListed = true;
for (const id of ['anna', 'ben', 'cara', 'dan', 'eve']) ofListed &&= (await ofRow(id).count()) === 1;
check(
  ofListed && (await ada.locator('#stack-office [data-key^="password:"], #stack-office [data-new-account]').count()) === 0,
  'and everyone else, with no passwords: this server signs people in through its provider',
);
await ofRow('eve').locator('[data-act="stackaccrole"]').click();
await ada.waitForSelector('#stack-office tr[data-account="eve"] [data-role="member"]');
check((await ofRow('eve').textContent()).includes('Administrator'), 'Ada makes Eve an administrator');
await ofRow('eve').locator('[data-act="stackaccrole"]').click();
await ada.waitForSelector('#stack-office tr[data-account="eve"] [data-role="administrator"]');
check((await ofRow('eve').textContent()).includes('Member'), 'and a member again');
await ada.keyboard.press('Escape');

await ada.click('#ribbon [data-act="stackdirectory"]');
await ada.waitForSelector('#stack-office [data-new-hub]');
check((await ada.locator('#stack-office section[data-hub]').count()) >= 3, "Hubs and projects shows the server's hubs");
// Every ask the page sends of the directory, counted while a step runs.
let ofAsked = [];
ada.on('request', (request) => {
  if (request.method() === 'POST' && request.url().includes('/api/directory/')) ofAsked.push(new URL(request.url()).pathname);
});
await ada.fill('#stack-office [data-key="new-hub"]', "Ada's office");
ofAsked = [];
await ada.dblclick('#stack-office [data-act="stackdirhub"]');
const ofHub = ada.locator('#stack-office section[data-hub]', { has: ada.locator('h3', { hasText: "Ada's office" }) });
await ofHub.first().waitFor();
await ada.waitForSelector('#stack-office [data-act="stackdirhub"]:not([disabled])');
check(
  ofAsked.length === 1 &&
    (await ofHub.count()) === 1 &&
    (await ada.inputValue('#stack-office [data-key="new-hub"]')) === '' &&
    (await ada.locator('#stack-office [data-problem="new-hub"]').count()) === 0 &&
    (await ofHub.textContent()).includes('People: Nobody yet'),
  'a double click on Add hub asks once, and adds the hub she named once, with nobody in it yet',
);
const ofHubId = await ofHub.getAttribute('data-hub');

const ofList = `#stack-office [data-key="hub-person:${ofHubId}"]`;
await ada.selectOption(ofList, ofAda);
await ada.selectOption(`#stack-office [data-key="hub-role:${ofHubId}"]`, 'external');
await ada.click(`#stack-office [data-act="stackdirhubperson"][data-a="${ofHubId}"]`);
await ada.waitForFunction(
  (hub) =>
    document.querySelector('#stack-hub')?.value === hub &&
    document.querySelector(`#stack-office section[data-hub="${hub}"]`)?.textContent.includes('External: Ada'),
  ofHubId,
);
check((await ada.locator('#browser [data-no-hub]').count()) === 0, 'she adds herself to it as External, and her page opens it, though it is no home of hers');

// The list she chose from no longer offers her: it shows someone it does offer, and Add adds them.
const ofNext = await ada.inputValue(ofList);
const ofOffered = await ada.locator(`${ofList} option`).evaluateAll((options) => options.map((option) => option.value));
check(ofNext !== '' && ofNext !== ofAda && ofOffered.includes(ofNext), 'the list she chose from falls back to someone it still offers');
const ofNextName = await ada.locator(`${ofList} option[value="${ofNext}"]`).textContent();
await ada.click(`#stack-office [data-act="stackdirhubperson"][data-a="${ofHubId}"]`);
await ada.waitForFunction(
  ([hub, name]) => document.querySelector(`#stack-office section[data-hub="${hub}"]`)?.textContent.includes(`External: Ada, ${name}`),
  [ofHubId, ofNextName],
);
check((await ada.locator(`#stack-office [data-problem="hub:${ofHubId}"]`).count()) === 0, 'and Add, pressed again, adds them');

// A list with no one chosen sends nothing, and says so beside it.
await ada.evaluate((list) => {
  document.querySelector(list).selectedIndex = -1;
}, ofList);
ofAsked = [];
await ada.click(`#stack-office [data-act="stackdirhubperson"][data-a="${ofHubId}"]`);
await ada.waitForSelector(`#stack-office [data-problem="hub:${ofHubId}"]`);
check(
  ofAsked.length === 0 && (await ada.textContent(`#stack-office [data-problem="hub:${ofHubId}"]`)) === 'Choose someone to add first.',
  'a list with no one chosen sends nothing, and says so',
);

// Her page can't read her hubs again this once: the screen says so, and shows the new project.
await ada.fill(`#stack-office [data-key="new-project:${ofHubId}"]`, 'First project');
const ofNoMe = (route) => route.abort();
await ada.route('**/api/me', ofNoMe);
await ada.click(`#stack-office [data-act="stackdirproject"][data-a="${ofHubId}"]`);
const ofProject = ofHub.locator('.stack-project', { has: ada.locator('h4', { hasText: 'First project' }) });
await ofProject.waitFor();
await ada.waitForSelector('#stack-office [data-problem="directory"]');
await ada.unroute('**/api/me', ofNoMe);
check(
  (await ada.textContent('#stack-office [data-problem="directory"]')).startsWith('Done, but your page could not read your hubs again: '),
  "when her page can't read her hubs again, the screen says so and still shows the new project",
);
const ofProjectId = await ofProject.getAttribute('data-project');
await ada.selectOption(`#stack-office [data-key="project-person:${ofProjectId}"]`, ofAda);
await ada.click(`#stack-office [data-act="stackdirprojectperson"][data-a="${ofProjectId}"]`);
await ada.waitForFunction(() => document.querySelector('#stack-project')?.textContent === 'First project');
await ada.waitForSelector('#saved[data-state="live"]');
check((await ada.locator('#stack-office [data-problem="directory"]').count()) === 0, 'she puts herself on it, her page opens it, and the note goes');

const ofRefused = `#stack-office [data-problem="new-team:${ofProjectId}"]`;
await ada.click(`#stack-office [data-act="stackdirteam"][data-a="${ofProjectId}"]`);
await ada.waitForSelector(ofRefused);
check((await ada.textContent(ofRefused)) === 'A team needs a name.', "a team with no name is refused beside its form, in the server's words");
await ada.fill(`#stack-office [data-key="new-team:${ofProjectId}"]`, 'Design');
await ada.press(`#stack-office [data-key="new-team:${ofProjectId}"]`, 'Enter');
const ofTeam = ofProject.locator('.stack-team');
await ofTeam.waitFor();
check((await ada.locator(ofRefused).count()) === 0, 'one named Design is added, and the refusal goes');
const ofTeamId = await ofTeam.getAttribute('data-team');
await ada.selectOption(`#stack-office [data-key="team-person:${ofProjectId}/${ofTeamId}"]`, ofAda);
await ada.click(`#stack-office [data-act="stackdirteamperson"][data-a="${ofProjectId}/${ofTeamId}"]`);
await ada.waitForFunction(
  (team) => document.querySelector(`#stack-office .stack-team[data-team="${team}"]`)?.textContent.startsWith('Design: Ada'),
  ofTeamId,
);
pass('she puts herself on the team');
await ada.keyboard.press('Escape');

await ada.reload();
await ada.waitForSelector('html[data-stack="ready"]');
await ada.waitForSelector('#saved[data-state="live"]');
check(
  (await ada.inputValue('#stack-hub')) === ofHubId &&
    (await ada.textContent('#stack-project')) === 'First project' &&
    (await ada.locator('#browser [data-no-hub]').count()) === 0,
  'loaded again, her page opens the hub she is External in, and its project',
);
await ada.click('#b-team');
await ada.waitForSelector('#dlg:not([hidden])');
check(
  (await ada.textContent('#dlg-b')).startsWith('Signed in as Ada.') && (await ada.locator('#dlg #stack-own').count()) === 0,
  'Your account offers her no password to change, on a server that keeps none',
);
await ada.keyboard.press('Escape');
await ofContext.close();

