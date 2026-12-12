// Signing in and choosing where to work.

import { C, api, initials } from './state.js';
import { reloadEarlyFrame, takeOverTheFrame } from './frame.js';
import { drawBrowser } from './browser.js';
import { openModel, stopOpening } from './open.js';
import { loadGeometry } from './shapes.js';
import { connect } from './channel.js';
import { drawTopBar } from './top-bar.js';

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
  drawTopBar();
  await loadGeometry();
  const { person } = C.me;
  drawHubs();
  $('#b-team').innerHTML = `<span class="avs" aria-hidden="true"><span class="av me">${esc(initials(person.name))}</span></span><span class="hide-s">${esc(person.name)}</span>`;
  CHG.stackhub = (select) => openHub(select.value);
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
    team.folders.flatMap((f) => (f.models || []).map((model) => ({ team: team.id, model }))),
  );
  if (models.length) await openModel(models[0].team, models[0].model);
  if (mine !== projectOpening) return; // another project was opened, or this one closed, while its model opened
  if (S.screen !== 'plan' && S.screen !== '3d') go(`plan:${S.view}`);
  else refresh();
}

async function refreshProject() {
  const mine = projectOpening;
  const data = await api(`/api/projects/${C.project}`);
  if (mine !== projectOpening) return; // another project was opened, or this one closed, while this came (even the same one again)
  C.data = data;
  C.models.clear();
  for (const team of C.data.teams) {
    for (const folder of team.folders) {
      for (const model of folder.models || []) C.models.set(model.id, model);
    }
  }
  $('#stack-project').textContent = C.data.project.name;
  $('#pal-browser-h small').textContent = `· ${C.data.project.name}`;
  drawBrowser();
}

ACT.stackproject = (button) => openProject(button.dataset.a);

export { boot, refreshProject, rereadMe };
