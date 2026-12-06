// An office's administration screens as markup (plan job 22.2, piece A139): the accounts, the
// directory's hubs, projects and teams with who is in each, and a person's change of their own
// password. Nothing here asks the server or reads the page: each takes the data the server answered
// and gives markup, so Node can test it (server/tests/browser/check_office_screens.mjs). `esc` is
// the page's own (demo/index.html). The screens' clicks are in office.js.

/** A refusal about `where`, in the server's words, or nothing. */
function problemLine(problems, where) {
  const words = problems[where];
  return words ? `<div class="note bad small" role="alert" data-problem="${esc(where)}">${esc(words)}</div>` : '';
}

/** A button's attributes while its request is out: it waits, and says so. */
const WAIT = ' disabled aria-busy="true"';

/** {@link WAIT} for a button whose request, the one whose refusal would show at `where`, is out. */
function waiting(busy, where) {
  return busy.has(where) ? WAIT : '';
}

/** A field kept as typed when the screen is drawn again. */
function field(label, key, attrs = '') {
  return `<label class="fld"><span>${esc(label)}</span><input class="inp" data-key="${esc(key)}" data-draft ${attrs}></label>`;
}

/**
 * Everyone with an account here, with their role and, on a server that keeps passwords, whether
 * they have one; what an administrator can change of each, and a new account. One's own account
 * offers nothing: a person changes their own password under Your account, and keeps their role.
 * A row whose request is out (`busy` holds `account:<id>`) has its buttons wait. Turning an account
 * off asks first: the row `confirming` names says what it does and offers Turn off or Keep.
 */
export function accountsHtml({ accounts, me, passwords, problems, busy = new Set(), confirming = null }) {
  const rows = accounts.map((account) => {
    const id = esc(account.id);
    const role = account.administrator ? 'Administrator' : 'Member';
    const wait = waiting(busy, `account:${account.id}`);
    let actions = '<span class="badge n">You</span>';
    if (account.id !== me) {
      const other = account.administrator ? 'member' : 'administrator';
      actions = `<button class="btn sm" data-act="stackaccrole" data-a="${id}" data-role="${other}"${wait}>Make ${other}</button>`;
      if (passwords) {
        actions +=
          ` <input class="inp" type="password" autocomplete="new-password" aria-label="New password for ${esc(account.name)}"` +
          ` data-key="password:${id}" data-draft data-enter="stackaccpassword" data-a="${id}">` +
          ` <button class="btn sm" data-act="stackaccpassword" data-a="${id}"${wait}>Give new password</button>`;
        if (account.password && confirming === account.id) {
          actions +=
            ` <span class="small" role="alert" data-confirm="${id}">Turn ${esc(account.name)} off? Their password goes and they are signed out everywhere.</span>` +
            ` <button class="btn sm" data-act="stackaccoffyes" data-a="${id}"${wait}>Turn off</button>` +
            ` <button class="btn sm" data-act="stackaccoffno" data-a="${id}">Keep</button>`;
        } else if (account.password) {
          actions += ` <button class="btn sm" data-act="stackaccoff" data-a="${id}"${wait}>Turn off</button>`;
        }
      }
    }
    const password = passwords ? `<td>${account.password ? 'Has a password' : 'No password'}</td>` : '';
    return (
      `<tr data-account="${id}"><td>${esc(account.name)}</td><td>${role}</td>${password}<td>${actions}` +
      `${problemLine(problems, `account:${account.id}`)}</td></tr>`
    );
  });
  const head = `<tr><th>Name</th><th>Role</th>${passwords ? '<th>Password</th>' : ''}<th></th></tr>`;
  let html = `<table class="props stack-accounts">${head}${rows.join('')}</table>`;
  if (passwords) {
    html +=
      '<section data-new-account><h3 class="lbl">New account</h3>' +
      field('Email address', 'new-address', 'type="email" autocomplete="off"') +
      field('Name', 'new-name', 'autocomplete="off"') +
      field('Password', 'new-password', 'type="password" autocomplete="new-password" data-enter="stackaccadd"') +
      '<label class="fld"><span>Role</span><select class="inp" data-key="new-role" data-draft>' +
      '<option value="member">Member</option><option value="administrator">Administrator</option></select></label>' +
      `<button class="btn pri" data-act="stackaccadd"${waiting(busy, 'new-account')}>Add account</button>` +
      `${problemLine(problems, 'new-account')}</section>`;
  } else {
    html +=
      '<p class="note info small">People sign in through this server\'s sign-in provider, so no one has a password here. ' +
      'Who signs in as whom is the server\'s setting; here, only the role changes.</p>';
  }
  return html;
}

/**
 * One person to add from `ids`, chosen by name, and its button, which waits while its request
 * (`where`) is out; nothing when there is no one.
 */
function adder(key, ids, nameOf, act, a, label, wait) {
  if (!ids.length) return '';
  const options = ids.map((id) => `<option value="${esc(id)}">${esc(nameOf(id))}</option>`).join('');
  return (
    `<select class="inp" data-key="${esc(key)}" data-draft aria-label="${esc(label)}">${options}</select>` +
    ` <button class="btn sm" data-act="${act}" data-a="${esc(a)}"${wait}>${esc(label)}</button>`
  );
}

/** A new name and its button, which waits while its request is out. */
function namer(key, act, a, label, wait) {
  return (
    `<input class="inp" data-key="${esc(key)}" data-draft data-enter="${act}" data-a="${esc(a)}" aria-label="${esc(label)} name" autocomplete="off">` +
    ` <button class="btn sm" data-act="${act}" data-a="${esc(a)}"${wait}>${esc(label)}</button>`
  );
}

/**
 * Every hub with its people and projects, each project with its people and teams, each team with
 * its people; and what an administrator adds to each. Someone is offered for a hub when they are
 * not in it, and for a project or a team from the hub's people when they are not on it already:
 * the directory takes a project's people from its hub. A button whose request is out (`busy` holds
 * where its refusal would show) waits. What went wrong with the screen as a whole shows first.
 */
export function directoryHtml({ directory, problems, busy = new Set() }) {
  const names = new Map(directory.people.map((person) => [person.id, person.name]));
  const nameOf = (id) => names.get(id) ?? id;
  const said = (ids) => (ids.length ? ids.map((id) => esc(nameOf(id))).join(', ') : 'Nobody yet');
  const without = (ids, taken) => ids.filter((id) => !taken.includes(id));
  const wait = (where) => waiting(busy, where);
  let html =
    problemLine(problems, 'directory') +
    `<section data-new-hub><h3 class="lbl">New hub</h3>${namer('new-hub', 'stackdirhub', '', 'Add hub', wait('new-hub'))}` +
    `${problemLine(problems, 'new-hub')}</section>`;
  if (!directory.hubs.length) {
    html += '<p class="small faint" data-empty>No hubs yet. Add the office\'s hub here, then its projects, teams and people.</p>';
  }
  for (const hub of directory.hubs) {
    const inHub = hub.people.map((person) => person.id);
    const users = hub.people.filter((person) => person.role !== 'external').map((person) => person.id);
    const externals = hub.people.filter((person) => person.role === 'external').map((person) => person.id);
    const everyone = directory.people.map((person) => person.id);
    html +=
      `<section data-hub="${esc(hub.id)}"><h3>${esc(hub.name)}</h3>` +
      `<p class="small"><b>People:</b> ${said(users)}<br><b>External:</b> ${said(externals)}</p>` +
      `<p>${adder(`hub-person:${hub.id}`, without(everyone, inHub), nameOf, 'stackdirhubperson', hub.id, 'Add to hub', wait(`hub:${hub.id}`))}` +
      (without(everyone, inHub).length
        ? ` <select class="inp" data-key="hub-role:${esc(hub.id)}" data-draft aria-label="As">` +
          '<option value="user">One of the hub\'s own</option><option value="external">External</option></select>'
        : '') +
      `</p>${problemLine(problems, `hub:${hub.id}`)}`;
    for (const project of hub.projects) {
      html +=
        `<div class="stack-project" data-project="${esc(project.id)}"><h4>${esc(project.name)}</h4>` +
        `<p class="small"><b>People:</b> ${said(project.people)}</p>` +
        `<p>${adder(`project-person:${project.id}`, without(inHub, project.people), nameOf, 'stackdirprojectperson', project.id, 'Add to project', wait(`project:${project.id}`))}</p>` +
        problemLine(problems, `project:${project.id}`);
      for (const team of project.teams) {
        const a = `${project.id}/${team.id}`;
        html +=
          `<div class="stack-team" data-team="${esc(team.id)}"><p class="small"><b>${esc(team.name)}:</b> ${said(team.people)}</p>` +
          `<p>${adder(`team-person:${a}`, without(inHub, team.people), nameOf, 'stackdirteamperson', a, 'Add to team', wait(`team:${a}`))}</p>` +
          `${problemLine(problems, `team:${a}`)}</div>`;
      }
      html +=
        `<p>${namer(`new-team:${project.id}`, 'stackdirteam', project.id, 'Add team', wait(`new-team:${project.id}`))}</p>` +
        `${problemLine(problems, `new-team:${project.id}`)}</div>`;
    }
    html +=
      `<p>${namer(`new-project:${hub.id}`, 'stackdirproject', hub.id, 'Add project', wait(`new-project:${hub.id}`))}</p>` +
      `${problemLine(problems, `new-project:${hub.id}`)}</section>`;
  }
  return html;
}

/**
 * A person's change of their own password, on a server that keeps passwords; its button waits
 * while the change is out (`busy`).
 */
export function ownPasswordHtml({ problems, changed, busy = false }) {
  return (
    '<section data-own-password><h3 class="lbl">Change your password</h3>' +
    field('Current password', 'own-current', 'type="password" autocomplete="current-password"') +
    field('New password', 'own-new', 'type="password" autocomplete="new-password" data-enter="stackownpassword"') +
    `<button class="btn" data-act="stackownpassword"${busy ? WAIT : ''}>Change password</button>` +
    (changed ? '<div class="note ok small" role="status" data-changed>Your password is changed. You are signed out everywhere else.</div>' : '') +
    `${problemLine(problems, 'own-password')}</section>`
  );
}
