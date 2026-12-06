// The Office tab's screens as markup (app/tools/office/screens.js, piece A139): what each account
// row offers and to whom, the new account on a server that keeps passwords and not on one that signs
// people in through a provider, who each hub, project and team offers to add, a refusal beside what
// it is about, buttons that wait while their request is out, turning an account off only once it is
// confirmed, and the change of one's own password. No browser needed; the routes these screens ask
// are the server's tests (tests/administration.rs, tests/local_accounts.rs), and the screens in use
// are the section sections/0740-an-office-run-from-the-page.mjs of the two-browser test.
//
//   node check_office_screens.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

// The page's own `esc` (demo/index.html), which the screens use as a global.
globalThis.esc = (s) =>
  String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

const here = dirname(fileURLToPath(import.meta.url));
const { accountsHtml, directoryHtml, ownPasswordHtml } = await import(
  pathToFileURL(resolve(here, '../../../app/tools/office/screens.js')).href
);

/** The markup of one account's row. */
const row = (html, id) => html.match(new RegExp(`<tr data-account="${id}">.*?</tr>`))?.[0] ?? '';
/** The values a select of this key offers, in order; null when there is no such select. */
function offered(html, key) {
  const select = html.match(new RegExp(`<select[^>]*data-key="${key}"[^>]*>(.*?)</select>`));
  return select ? [...select[1].matchAll(/<option value="([^"]*)"/g)].map((m) => m[1]) : null;
}
/** The words of the refusal shown at `where`, or null. */
const refusal = (html, where) => html.match(new RegExp(`data-problem="${where}">(.*?)</div>`))?.[1] ?? null;
/** The data-act of every button in `html` that waits (disabled, and busy for a reader), in order. */
const waitingActs = (html) => [...html.matchAll(/<button [^>]*data-act="([^"]*)"[^>]*>/g)].filter((m) => / disabled aria-busy="true"/.test(m[0])).map((m) => m[1]);

// --- Accounts ---

const accounts = [
  { id: 'ada', name: 'Ada', administrator: true, password: true },
  { id: 'eve', name: 'Eve <Q>', administrator: false, password: true },
  { id: 'kai', name: 'Kai', administrator: true, password: false },
];

{
  const html = accountsHtml({ accounts, me: 'ada', passwords: true, problems: { 'account:eve': 'Too <short>.' } });
  // One's own row offers nothing: only "You".
  assert.match(row(html, 'ada'), /<span class="badge n">You<\/span>/);
  assert.doesNotMatch(row(html, 'ada'), /data-act=/);
  // Another's role turns the other way.
  assert.match(row(html, 'eve'), /data-act="stackaccrole" data-a="eve" data-role="administrator">Make administrator</);
  assert.match(row(html, 'kai'), /data-act="stackaccrole" data-a="kai" data-role="member">Make member</);
  // A new password for each other account, by Enter or the button; turning off only one with a password.
  assert.match(row(html, 'eve'), /data-key="password:eve" data-draft data-enter="stackaccpassword" data-a="eve"/);
  assert.match(row(html, 'eve'), /data-act="stackaccpassword" data-a="eve">Give new password</);
  assert.match(row(html, 'eve'), /data-act="stackaccoff" data-a="eve">Turn off</);
  assert.doesNotMatch(row(html, 'kai'), /stackaccoff/);
  assert.match(row(html, 'eve'), /<td>Has a password<\/td>/);
  assert.match(row(html, 'kai'), /<td>No password<\/td>/);
  // Names and refusals are the page's text, never its markup; a refusal sits in its account's row.
  assert.match(row(html, 'eve'), /<td>Eve &lt;Q&gt;<\/td>/);
  assert.equal(refusal(row(html, 'eve'), 'account:eve'), 'Too &lt;short&gt;.');
  assert.equal(refusal(html, 'account:kai'), null);
  // A new account: address, name, password (Enter adds it), role.
  assert.match(html, /<section data-new-account>/);
  for (const key of ['new-address', 'new-name', 'new-password']) assert.match(html, new RegExp(`data-key="${key}" data-draft`));
  assert.match(html, /data-key="new-password" data-draft type="password" autocomplete="new-password" data-enter="stackaccadd"/);
  assert.deepEqual(offered(html, 'new-role'), ['member', 'administrator']);
  assert.match(html, /data-act="stackaccadd">Add account</);
  assert.equal(refusal(html, 'new-account'), null);
  assert.equal(refusal(accountsHtml({ accounts, me: 'ada', passwords: true, problems: { 'new-account': 'No.' } }), 'new-account'), 'No.');
}

{
  // While a row's request is out its buttons wait, and only its own; the field to type in stays.
  const html = accountsHtml({ accounts, me: 'ada', passwords: true, problems: {}, busy: new Set(['account:eve']) });
  assert.deepEqual(waitingActs(row(html, 'eve')), ['stackaccrole', 'stackaccpassword', 'stackaccoff']);
  assert.match(row(html, 'eve'), /data-key="password:eve" data-draft data-enter/);
  assert.deepEqual(waitingActs(row(html, 'kai')), []);
  assert.deepEqual(waitingActs(html), ['stackaccrole', 'stackaccpassword', 'stackaccoff']);
  const adding = accountsHtml({ accounts, me: 'ada', passwords: true, problems: {}, busy: new Set(['new-account']) });
  assert.deepEqual(waitingActs(adding), ['stackaccadd']);
  assert.deepEqual(waitingActs(accountsHtml({ accounts, me: 'ada', passwords: true, problems: {} })), []);
}

{
  // Turning an account off asks first, in its own row: what it does, then Turn off or Keep.
  const html = accountsHtml({ accounts, me: 'ada', passwords: true, problems: {}, confirming: 'eve' });
  assert.match(
    row(html, 'eve'),
    /<span class="small" role="alert" data-confirm="eve">Turn Eve &lt;Q&gt; off\? Their password goes and they are signed out everywhere\.<\/span> <button class="btn sm" data-act="stackaccoffyes" data-a="eve">Turn off<\/button> <button class="btn sm" data-act="stackaccoffno" data-a="eve">Keep<\/button>/,
  );
  assert.doesNotMatch(row(html, 'eve'), /data-act="stackaccoff"/);
  // The rows not asked about are as before; one with no password has nothing to turn off.
  assert.doesNotMatch(html.replace(row(html, 'eve'), ''), /data-confirm|stackaccoffyes|stackaccoffno/);
  const passwordless = accountsHtml({ accounts, me: 'ada', passwords: true, problems: {}, confirming: 'kai' });
  assert.doesNotMatch(passwordless, /data-confirm|stackaccoffyes|stackaccoffno/);
  // While the turning off is out, its button waits; Keep never does.
  const out = accountsHtml({ accounts, me: 'ada', passwords: true, problems: {}, busy: new Set(['account:eve']), confirming: 'eve' });
  assert.deepEqual(waitingActs(row(out, 'eve')), ['stackaccrole', 'stackaccpassword', 'stackaccoffyes']);
}

{
  // A server that signs people in through a provider keeps no passwords: only the role changes.
  const html = accountsHtml({ accounts, me: 'ada', passwords: false, problems: {} });
  assert.match(row(html, 'eve'), /data-role="administrator">Make administrator</);
  assert.doesNotMatch(html, /password:|stackaccpassword|stackaccoff|data-new-account|stackaccadd|Has a password|<th>Password/);
  assert.match(html, /<p class="note info small">People sign in through this server's sign-in provider, so no one has a password here\./);
}

// --- Hubs, projects and teams ---

const people = [
  { id: 'ada', name: 'Ada' },
  { id: 'bo', name: 'Bo' },
  { id: 'cy', name: 'Cy' },
  { id: 'di', name: 'Di' },
];

{
  // No hub yet: the new hub, and what to do next.
  const html = directoryHtml({ directory: { people, hubs: [] }, problems: {} });
  assert.match(html, /<section data-new-hub>.*data-key="new-hub" data-draft data-enter="stackdirhub"/);
  assert.match(html, /data-act="stackdirhub" data-a="">Add hub</);
  assert.match(html, /<p class="small faint" data-empty>No hubs yet\. Add the office's hub here, then its projects, teams and people\.<\/p>/);
  assert.equal(refusal(directoryHtml({ directory: { people, hubs: [] }, problems: { 'new-hub': 'A hub needs a name.' } }), 'new-hub'), 'A hub needs a name.');
}

{
  const team = { id: 't1', name: 'Design <team>', people: ['ada'] };
  const project = { id: 'p1', name: 'House', people: ['ada', 'bo'], teams: [team] };
  const hub = { id: 'h1', name: 'Office', people: [{ id: 'ada', role: 'user' }, { id: 'bo', role: 'user' }, { id: 'cy', role: 'external' }], projects: [project] };
  const empty = { id: 'h2', name: 'Other', people: [], projects: [] };
  const problems = { 'hub:h1': 'Hub no.', 'project:p1': 'Project no.', 'team:p1/t1': 'Team no.', 'new-team:p1': 'Name no.', 'new-project:h1': 'New no.' };
  const html = directoryHtml({ directory: { people, hubs: [hub, empty] }, problems });
  assert.doesNotMatch(html, /data-empty/);
  const h1 = html.match(/<section data-hub="h1">.*?<\/section>/)[0];
  // A hub's own people and its external ones, by name; nobody, said so.
  assert.match(h1, /<b>People:<\/b> Ada, Bo<br><b>External:<\/b> Cy<\/p>/);
  assert.match(html, /<section data-hub="h2"><h3>Other<\/h3><p class="small"><b>People:<\/b> Nobody yet<br><b>External:<\/b> Nobody yet/);
  // Added to a hub: everyone not in it, as its own or external.
  assert.deepEqual(offered(h1, 'hub-person:h1'), ['di']);
  assert.deepEqual(offered(h1, 'hub-role:h1'), ['user', 'external']);
  assert.deepEqual(offered(html, 'hub-person:h2'), ['ada', 'bo', 'cy', 'di']);
  // Added to a project or a team: the hub's people not on it already.
  assert.deepEqual(offered(h1, 'project-person:p1'), ['cy']);
  assert.match(h1, /data-act="stackdirprojectperson" data-a="p1">Add to project</);
  assert.deepEqual(offered(h1, 'team-person:p1/t1'), ['bo', 'cy']);
  assert.match(h1, /data-act="stackdirteamperson" data-a="p1\/t1">Add to team</);
  assert.match(h1, /<b>Design &lt;team&gt;:<\/b> Ada<\/p>/);
  // A new team in a project, a new project in a hub, by Enter or the button.
  assert.match(h1, /data-key="new-team:p1" data-draft data-enter="stackdirteam" data-a="p1"/);
  assert.match(h1, /data-key="new-project:h1" data-draft data-enter="stackdirproject" data-a="h1"/);
  // Each refusal beside what it is about.
  for (const [where, words] of Object.entries(problems)) assert.equal(refusal(h1, where), words);
  assert.equal(refusal(html, 'hub:h2'), null);
  assert.deepEqual(waitingActs(html), []);
  // Each button waits while its own request is out, and no other.
  const busy = new Set(['new-hub', 'hub:h1', 'project:p1', 'team:p1/t1', 'new-team:p1', 'new-project:h1']);
  const waits = directoryHtml({ directory: { people, hubs: [hub, empty] }, problems: {}, busy });
  assert.deepEqual(waitingActs(waits), [
    'stackdirhub', 'stackdirhubperson', 'stackdirprojectperson', 'stackdirteamperson', 'stackdirteam', 'stackdirproject',
  ]);
  for (const where of busy) {
    const one = directoryHtml({ directory: { people, hubs: [hub, empty] }, problems: {}, busy: new Set([where]) });
    assert.equal(waitingActs(one).length, 1, where);
  }
  const other = directoryHtml({ directory: { people, hubs: [hub, empty] }, problems: {}, busy: new Set(['hub:h2']) });
  assert.match(other, /data-act="stackdirhubperson" data-a="h2" disabled aria-busy="true">/);
  assert.match(other, /data-act="stackdirhubperson" data-a="h1">/);
  // What went wrong with the screen as a whole shows first, before the new hub.
  const whole = directoryHtml({ directory: { people, hubs: [hub] }, problems: { directory: 'Done, but <no>.' } });
  assert.ok(whole.startsWith('<div class="note bad small" role="alert" data-problem="directory">Done, but &lt;no&gt;.</div><section data-new-hub>'));
  assert.doesNotMatch(html, /data-problem="directory"/);
}

{
  // Everyone in the hub already, on the project and on the team: nothing to add, and no role to choose.
  const team = { id: 't1', name: 'T', people: ['ada'] };
  const hub = { id: 'h1', name: 'H', people: people.map(({ id }) => ({ id, role: 'user' })), projects: [] };
  const full = directoryHtml({ directory: { people, hubs: [hub] }, problems: {} });
  assert.equal(offered(full, 'hub-person:h1'), null);
  assert.equal(offered(full, 'hub-role:h1'), null);
  assert.doesNotMatch(full, /stackdirhubperson/);
  const small = { ...hub, people: [{ id: 'ada', role: 'user' }], projects: [{ id: 'p1', name: 'P', people: ['ada'], teams: [team] }] };
  const done = directoryHtml({ directory: { people, hubs: [small] }, problems: {} });
  assert.equal(offered(done, 'project-person:p1'), null);
  assert.equal(offered(done, 'team-person:p1/t1'), null);
  // Someone the directory has no name for is shown by their ID.
  const unknown = directoryHtml({ directory: { people, hubs: [{ ...small, people: [{ id: 'zz', role: 'user' }] }] }, problems: {} });
  assert.match(unknown, /<b>People:<\/b> zz<br>/);
}

// --- One's own password ---

{
  const html = ownPasswordHtml({ problems: {}, changed: false });
  assert.match(html, /data-key="own-current" data-draft type="password" autocomplete="current-password"/);
  assert.match(html, /data-key="own-new" data-draft type="password" autocomplete="new-password" data-enter="stackownpassword"/);
  assert.match(html, /data-act="stackownpassword">Change password</);
  assert.doesNotMatch(html, /data-changed|data-problem/);
  const changed = ownPasswordHtml({ problems: {}, changed: true });
  assert.match(changed, /role="status" data-changed>Your password is changed\. You are signed out everywhere else\.</);
  const refused = ownPasswordHtml({ problems: { 'own-password': "That isn't your current password." }, changed: false });
  assert.equal(refusal(refused, 'own-password'), 'That isn&#39;t your current password.');
  // While the change is out its button waits.
  assert.deepEqual(waitingActs(html), []);
  assert.deepEqual(waitingActs(ownPasswordHtml({ problems: {}, changed: false, busy: true })), ['stackownpassword']);
}

console.log('check_office_screens: ok');
