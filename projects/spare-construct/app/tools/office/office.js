// Tool: the Office tab, an office's own server run from the page (plan job 22.2, piece A139; note
// CON-A23-F2-P1). An administrator manages the accounts (a new account, a new password, the role,
// turning one off) and the directory's hubs, projects and teams with who is in each; everyone
// changes their own password under Your account. The markup is screens.js; here are the clicks.
// They ask the server's routes (server/src/local_accounts.rs, server/src/administration.rs), which
// decide: a refusal is shown in the server's words beside what was asked, and what was typed stays.

import { register } from '../../core/registry.js';
import { C, api, post } from '../../core/state.js';
import { redraw } from '../../core/dialogs.js';
import { rereadMe } from '../../core/hub.js';
import { accountsHtml, directoryHtml, ownPasswordHtml } from './screens.js';

// The Office screen on show: which one, what the server answered, its refusals by where they
// belong, the requests out by the same keys (their buttons wait), and the account whose turning off
// is being asked about.
const office = { which: null, data: null, problems: {}, seq: 0, busy: new Set(), confirming: null };
// The change of one's own password under Your account, and whether it is out.
const own = { problems: {}, changed: false, busy: false };

const enc = encodeURIComponent;
const fieldIn = (root, key) => (root ? $$('[data-key]', root).find((el) => el.dataset.key === key) : undefined);
const valueOf = (key) => fieldIn($('#stack-office'), key)?.value ?? '';
const clear = (key) => {
  const input = fieldIn($('#stack-office'), key);
  if (input) input.value = '';
};

function draw() {
  const root = $('#stack-office');
  if (!root || $('#dlg').hidden || !office.data) return;
  const { which, data, problems, busy, confirming } = office;
  const html =
    which === 'accounts'
      ? accountsHtml({ accounts: data.accounts, me: C.me.person.id, passwords: Boolean(C.me.passwords), problems, busy, confirming })
      : directoryHtml({ directory: data, problems, busy });
  redraw(root, html);
}

/** Reads the screen's data again; only the latest read is shown. */
async function load() {
  const mine = (office.seq += 1);
  let data;
  try {
    data = await api(office.which === 'accounts' ? '/api/accounts' : '/api/directory');
  } catch (error) {
    const root = $('#stack-office');
    if (mine === office.seq && root) redraw(root, `<div class="note bad small" role="alert">${esc(error.message)}</div>`);
    return;
  }
  if (mine !== office.seq) return;
  office.data = data;
  draw();
}

function open(which, title) {
  Object.assign(office, { which, data: null, problems: {}, confirming: null });
  const body = `<div id="stack-office" class="stack-manage" data-which="${which}"><p class="small faint">Loading.</p></div>`;
  openDlg(title, body, '<button class="btn" data-act="dgclose">Close</button>');
  return load();
}

/**
 * Asks the server for a change, once: while it is out, its buttons wait and a second ask of the
 * same (a double click, Enter again) does nothing. Refused, the refusal is shown at `where` in the
 * server's words; done, `after()` runs (it empties what was typed for it) and the screen is read
 * again. A change of the directory can change the person's own hubs, so the page reads them again
 * too; if that fails, the screen says so at its top and is read again all the same.
 */
async function ask(path, body, where, after) {
  if (office.busy.has(where)) return;
  office.busy.add(where);
  delete office.problems[where];
  delete office.problems.directory;
  draw();
  try {
    await post(path, body);
    after?.();
  } catch (error) {
    office.problems[where] = error.message;
    return;
  } finally {
    office.busy.delete(where);
    draw();
  }
  if (office.which === 'directory') {
    try {
      await rereadMe();
    } catch (error) {
      office.problems.directory = `Done, but your page could not read your hubs again: ${error.message}`;
    }
  }
  await load();
}

/**
 * The person chosen in the list `key`, or '' with "Choose someone" shown at `where`: a list with
 * nothing chosen sends nothing.
 */
function chosen(key, where) {
  const person = valueOf(key);
  if (!person) {
    office.problems[where] = 'Choose someone to add first.';
    draw();
  }
  return person;
}

ACT.stackaccounts = () => open('accounts', 'Accounts');
ACT.stackdirectory = () => open('directory', 'Hubs and projects');

// --- Accounts ---

ACT.stackaccrole = (button) => {
  const id = button.dataset.a;
  ask(`/api/accounts/${enc(id)}/role`, { role: button.dataset.role }, `account:${id}`);
};

ACT.stackaccpassword = (source) => {
  const id = source.dataset.a;
  ask(`/api/accounts/${enc(id)}/password`, { password: valueOf(`password:${id}`) }, `account:${id}`, () => clear(`password:${id}`));
};

// Turning an account off ends its sessions and takes its password: the row asks first.
ACT.stackaccoff = (button) => {
  office.confirming = button.dataset.a;
  draw();
};

ACT.stackaccoffno = () => {
  office.confirming = null;
  draw();
};

ACT.stackaccoffyes = (button) => {
  const id = button.dataset.a;
  office.confirming = null;
  ask(`/api/accounts/${enc(id)}/off`, {}, `account:${id}`);
};

ACT.stackaccadd = () => {
  const typed = ['new-address', 'new-name', 'new-password'];
  const [address, name, password] = typed.map(valueOf);
  const body = { address, name, password, role: valueOf('new-role') || 'member' };
  ask('/api/accounts', body, 'new-account', () => typed.forEach(clear));
};

// --- Hubs, projects and teams ---

ACT.stackdirhub = () => ask('/api/directory/hubs', { name: valueOf('new-hub') }, 'new-hub', () => clear('new-hub'));

ACT.stackdirhubperson = (button) => {
  const hub = button.dataset.a;
  const person = chosen(`hub-person:${hub}`, `hub:${hub}`);
  if (!person) return;
  const body = { person, role: valueOf(`hub-role:${hub}`) || 'user' };
  ask(`/api/directory/hubs/${enc(hub)}/people`, body, `hub:${hub}`);
};

ACT.stackdirproject = (source) => {
  const hub = source.dataset.a;
  const key = `new-project:${hub}`;
  ask('/api/directory/projects', { hub, name: valueOf(key) }, key, () => clear(key));
};

ACT.stackdirprojectperson = (button) => {
  const project = button.dataset.a;
  const person = chosen(`project-person:${project}`, `project:${project}`);
  if (person) ask(`/api/directory/projects/${enc(project)}/people`, { person }, `project:${project}`);
};

ACT.stackdirteam = (source) => {
  const project = source.dataset.a;
  const key = `new-team:${project}`;
  ask(`/api/directory/projects/${enc(project)}/teams`, { name: valueOf(key) }, key, () => clear(key));
};

ACT.stackdirteamperson = (button) => {
  const both = button.dataset.a;
  const [project, team] = both.split('/');
  const path = `/api/directory/projects/${enc(project)}/teams/${enc(team)}/people`;
  const person = chosen(`team-person:${both}`, `team:${both}`);
  if (person) ask(path, { person }, `team:${both}`);
};

// --- One's own password, under Your account ---

function drawOwn() {
  const root = $('#stack-own');
  if (root) redraw(root, ownPasswordHtml(own));
}

// Asked once: while the change is out its button waits, and a second ask does nothing.
ACT.stackownpassword = async () => {
  if (own.busy) return;
  const root = $('#stack-own');
  const current = fieldIn(root, 'own-current');
  const next = fieldIn(root, 'own-new');
  Object.assign(own, { changed: false, busy: true });
  delete own.problems['own-password'];
  drawOwn();
  try {
    await post('/api/me/password', { current: current?.value ?? '', password: next?.value ?? '' });
  } catch (error) {
    own.problems['own-password'] = error.message;
    return;
  } finally {
    own.busy = false;
    drawOwn();
  }
  for (const input of [current, next]) if (input) input.value = '';
  own.changed = true;
  drawOwn();
};

// Your account opens afresh each time: nothing refused or changed is still shown from before.
register.accountParts({
  id: 'password',
  order: 10,
  html: () => {
    if (!C.me.passwords) return '';
    Object.assign(own, { problems: {}, changed: false, busy: false });
    return `<div id="stack-own">${ownPasswordHtml(own)}</div>`;
  },
});

// The Office tab, for an administrator only: the server refuses everyone else whatever they ask.
register.ribbons({
  id: 'office',
  order: 980,
  ribbon: (config) => {
    if (!C.me?.administrator) return;
    config.tabs.push({
      id: 'office',
      label: 'Office',
      panels: [
        {
          label: 'Administration',
          items: [
            { label: 'Accounts', icon: 'user', act: 'stackaccounts', tip: 'Everyone with an account on this server and their role; where the server keeps passwords, new accounts and new passwords.' },
            { label: 'Hubs and projects', icon: 'team', act: 'stackdirectory', tip: 'The hubs, projects and teams this server keeps, and who is in each.' },
          ],
        },
      ],
    });
  },
});
