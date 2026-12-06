// Signing in and choosing where to work.

import { C, api, initials, say } from './state.js';
import { reloadEarlyFrame, takeOverTheFrame } from './frame.js';
import { drawBrowser } from './browser.js';
import { openModel, stopOpening } from './open.js';
import { loadGeometry } from './shapes.js';
import { connect } from './channel.js';
import { listen } from './directory-live.js';

// --- Signing in and choosing where to work ---

async function boot() {
  reloadEarlyFrame();
  try {
    C.me = await api('/api/me');
  } catch (e) {
    if (e.status !== 401) throw e;
    document.documentElement.dataset.stack = 'signin';
    return;
  }
  takeOverTheFrame();
  await loadGeometry();
  const { person } = C.me;
  drawHubs();
  $('#b-team').innerHTML = `<span class="avs" aria-hidden="true"><span class="av me">${esc(initials(person.name))}</span></span><span class="hide-s">${esc(person.name)}</span>`;
  CHG.stackhub = (select) => openHub(select.value);
  listen(directoryChanged);
  await openFirstHub();
  document.documentElement.dataset.stack = 'ready';
}

/**
 * Opens the person's home hub, or the first hub they are in when they have no home (someone only
 * ever added as External has none). A person in no hub at all (the first administrator of a new
 * server) has nothing to open: the browser says what to do next (core/browser.js).
 */
async function openFirstHub() {
  const first = C.me.person.home_hub ?? C.me.hubs[0]?.id;
  if (first) await openHub(first);
  else refresh();
}

function drawHubs() {
  $('#stack-hub').innerHTML = C.me.hubs
    .map((hub) => `<option value="${esc(hub.id)}">${esc(hub.name)} (${hub.role === 'external' ? 'external' : 'home'})</option>`)
    .join('');
  if (C.hub) $('#stack-hub').value = C.hub.id;
}

/**
 * Reads again who the person is and the hubs they are in, after an administrator changed the
 * directory (tools/office/office.js). The hub list shows them; a person in no hub until now opens
 * their first one as the page does at the start, and the hub open with no project open is read
 * again for its projects. An open project is left as it is.
 */
async function rereadMe() {
  C.me = await api('/api/me');
  drawHubs();
  if (!C.hub) await openFirstHub();
  else if (!C.project) await openHub(C.hub.id);
  else refresh();
}

/**
 * Reads again what the directory says of this person after it changed (the server's directory
 * notice, core/directory-live.js, or this page's own change, core/files.js): their hubs; the open
 * hub's projects and people, and its bin for an administrator; and the open project's teams. A hub
 * they are no longer in closes, and their first hub opens. A project that is closed to them now (in
 * the bin, or they were taken off it) closes, saying so, and the hub's first project opens. A person
 * with no project open opens the hub's first one as soon as there is one.
 */
async function directoryChanged() {
  C.me = await api('/api/me');
  drawHubs();
  if (C.hub && !C.me.hubs.some((hub) => hub.id === C.hub.id)) {
    closeProject();
    Object.assign(C, { hub: null, people: null, projects: [] });
  }
  if (!C.hub) {
    await openFirstHub();
    return;
  }
  const mine = hubOpening;
  const data = await api(`/api/hubs/${C.hub.id}`);
  if (mine !== hubOpening) return; // another hub was opened while this came
  Object.assign(C, { hub: data.hub, people: data, projects: data.projects });
  if (C.project && !data.projects.some((project) => project.id === C.project)) {
    say(`${C.data?.project.name ?? 'The project'} is closed to you now.`);
    await openHub(C.hub.id);
  } else if (C.project) await refreshProject();
  else if (data.projects.length) await openProject(data.projects[0].id);
  else refresh();
}

// Which opening of a hub, and of a project, is the latest: one still waiting for an answer when a
// later one has begun, or the project was closed, stops where it is and changes nothing.
let hubOpening = 0;
let projectOpening = 0;

async function openHub(id) {
  const mine = (hubOpening += 1);
  $('#stack-hub').value = id;
  const data = await api(`/api/hubs/${id}`);
  if (mine !== hubOpening) return;
  C.hub = data.hub;
  C.people = data;
  C.projects = data.projects;
  closeProject();
  if (data.projects.length) await openProject(data.projects[0].id);
  else refresh();
}

function closeProject() {
  stopOpening();
  projectOpening += 1; // an opening of a project, or a read of one, still on its way stops where it is
  if (C.socket) {
    C.socket.onclose = null;
    C.socket.close();
  }
  Object.assign(C, { socket: null, connected: false, project: null, data: null, model: null });
  Object.assign(C, { pending: [], links: [], log: [], readOnly: false, owedFrom: undefined, waitingCheckpoints: [] });
  for (const map of [C.elements, C.claims, C.linked, C.fixed, C.applying]) map.clear();
  C.watching.clear();
  S.sel = null;
  S.tool = 'select';
  $('#stack-project').textContent = '';
  $('#saved').textContent = '';
}

async function openProject(id) {
  closeProject();
  const mine = projectOpening;
  C.project = id;
  await refreshProject();
  if (mine !== projectOpening) return;
  C.head = C.data.head;
  connect();
  const models = C.data.teams.flatMap((team) =>
    team.folders.filter((f) => f.kind === 'wip').flatMap((f) => f.models.map((model) => ({ team: team.id, model }))),
  );
  if (models.length) await openModel(models[0].team, models[0].model);
  if (mine !== projectOpening) return; // another project was opened, or this one closed, while its model opened
  if (S.screen !== 'plan' && S.screen !== '3d') go(`plan:${S.view}`);
  else refresh();
}

/**
 * Reads the open project's teams and folders again. C.models holds the models of the WIP folders the
 * person sees, the ones a page opens. The open model takes its new name, if it was renamed; one that
 * is no longer among them (its team put it in the bin) closes, saying so, and the project opens
 * afresh.
 */
async function refreshProject() {
  const mine = projectOpening;
  const data = await api(`/api/projects/${C.project}`);
  if (mine !== projectOpening) return; // another project was opened, or this one closed, while this came (even the same one again)
  C.data = data;
  C.models.clear();
  for (const team of C.data.teams) {
    for (const folder of team.folders) {
      if (folder.kind === 'wip') for (const model of folder.models) C.models.set(model.id, model);
    }
  }
  $('#stack-project').textContent = C.data.project.name;
  $('#pal-browser-h small').textContent = `· ${C.data.project.name}`;
  drawBrowser();
  const fresh = C.model && C.models.get(C.model.id);
  if (fresh) Object.assign(C.model, { name: fresh.name, package: fresh.package });
  else if (C.model) {
    say(`${C.model.name} is no longer in your team’s WIP folder.`);
    await openProject(C.project);
  }
}

// The project's folders read again after they changed: one read at a time, and one more after it
// however many changes came meanwhile, so a change this page made and the server's notice of it
// (core/channel.js, `folders`) never close a binned model twice.
let foldersReading = null;
let foldersAgain = false;

/** Reads the open project's folders again (refreshProject), once for any number of changes. */
function foldersChanged() {
  if (foldersReading) {
    foldersAgain = true;
    return foldersReading;
  }
  foldersReading = (async () => {
    try {
      do {
        foldersAgain = false;
        if (C.project) await refreshProject();
      } while (foldersAgain);
    } finally {
      foldersReading = null;
    }
  })();
  return foldersReading;
}

ACT.stackproject = (button) => openProject(button.dataset.a);

export { boot, directoryChanged, foldersChanged, openProject, refreshProject, rereadMe };
