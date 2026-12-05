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

// The Office screen on show: which one, what the server answered, and its refusals by where they belong.
const office = { which: null, data: null, problems: {}, seq: 0 };
// The change of one's own password under Your account.
const own = { problems: {}, changed: false };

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
  const { which, data, problems } = office;
  const html =
    which === 'accounts'
      ? accountsHtml({ accounts: data.accounts, me: C.me.person.id, passwords: Boolean(C.me.passwords), problems })
      : directoryHtml({ directory: data, problems });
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
  Object.assign(office, { which, data: null, problems: {} });
  const body = `<div id="stack-office" class="stack-manage" data-which="${which}"><p class="small faint">Loading.</p></div>`;
  openDlg(title, body, '<button class="btn" data-act="dgclose">Close</button>');
  return load();
}

/**
 * Asks the server for a change. Refused, the refusal is shown at `where` in the server's words;
 * done, `after()` runs (it empties what was typed for it) and the screen is read again. A change
 * of the directory can change the person's own hubs, so the page reads them again too.
 */
async function ask(path, body, where, after) {
  delete office.problems[where];
  try {
    await post(path, body);
  } catch (error) {
    office.problems[where] = error.message;
    draw();
    return;
  }
  after?.();
  if (office.which === 'directory') await rereadMe();
  await load();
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

ACT.stackaccoff = (button) => {
  const id = button.dataset.a;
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
  const body = { person: valueOf(`hub-person:${hub}`), role: valueOf(`hub-role:${hub}`) || 'user' };
  ask(`/api/directory/hubs/${enc(hub)}/people`, body, `hub:${hub}`);
};

ACT.stackdirproject = (source) => {
  const hub = source.dataset.a;
  const key = `new-project:${hub}`;
  ask('/api/directory/projects', { hub, name: valueOf(key) }, key, () => clear(key));
};

ACT.stackdirprojectperson = (button) => {
  const project = button.dataset.a;
  ask(`/api/directory/projects/${enc(project)}/people`, { person: valueOf(`project-person:${project}`) }, `project:${project}`);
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
  ask(path, { person: valueOf(`team-person:${both}`) }, `team:${both}`);
};

// --- One's own password, under Your account ---

function drawOwn() {
  const root = $('#stack-own');
  if (root) redraw(root, ownPasswordHtml(own));
}

ACT.stackownpassword = async () => {
  const root = $('#stack-own');
  const current = fieldIn(root, 'own-current');
  const next = fieldIn(root, 'own-new');
  own.changed = false;
  delete own.problems['own-password'];
  try {
    await post('/api/me/password', { current: current?.value ?? '', password: next?.value ?? '' });
  } catch (error) {
    own.problems['own-password'] = error.message;
    drawOwn();
    return;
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
    Object.assign(own, { problems: {}, changed: false });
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
