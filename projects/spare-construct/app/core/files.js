// Making, renaming and binning projects and models from the project browser (plan job 26.1): each
// asks the server (server/src/projects.rs for a hub's projects, an administrator's; server/src/
// models.rs for a team's models, the team's), then reads again what changed. The other pages see
// it from the server's notices: the directory's (core/directory-live.js) and the project's
// `folders` (core/channel.js). The markup is core/files-screens.js. A dialog's button waits while
// its request is out, so a double click asks once; a refusal shows in the dialog, in the server's
// words.

import { C, api, post, say } from './state.js';
import { directoryChanged, foldersChanged, openProject } from './hub.js';
import { openModel } from './open.js';
import {
  binProjectDialog,
  deleteModelDialog,
  newModelDialog,
  newProjectDialog,
  renameModelDialog,
  renameProjectDialog,
} from './files-screens.js';

/** What is out: one request a dialog at a time. */
let asking = false;

/** The value a dialog's field of this key holds now, without the spaces around it. */
const valueOf = (key) => ($(`#dlg-b [data-key="${key}"]`)?.value ?? '').trim();

function show({ title, body, foot }) {
  openDlg(title, body, foot);
}

/** Shows a dialog's refusal, and lets its button be pressed again. */
function refused(words) {
  const line = $('#dlg-b [data-problem="dialog"]');
  if (line) {
    line.textContent = words;
    line.hidden = false;
  }
  for (const button of $$('#dlg-f .btn.pri')) {
    button.disabled = false;
    button.removeAttribute('aria-busy');
  }
}

/**
 * Asks once: while a request is out another press does nothing, and the dialog's button waits.
 * Closes the dialog and runs `after` when it is done; shows the refusal when it isn't.
 */
async function ask(path, body, after) {
  if (asking) return;
  asking = true;
  for (const button of $$('#dlg-f .btn.pri')) {
    button.disabled = true;
    button.setAttribute('aria-busy', 'true');
  }
  let answer;
  try {
    answer = await post(path, body);
  } catch (error) {
    refused(error.message);
    return;
  } finally {
    asking = false;
  }
  closeDlg();
  await after(answer);
}

/** The open project's row in the hub's list. */
const openProjectRow = () => C.projects.find((project) => project.id === C.project) ?? C.data?.project;

// --- A hub's projects: an administrator's ---

ACT.stacknewproject = () => {
  if (C.hub) show(newProjectDialog({ hubName: C.hub.name }));
};

ACT.stackmakeproject = () => {
  const body = { hub: C.hub.id, name: valueOf('np-name'), number: valueOf('np-number'), team: valueOf('np-team') };
  return ask('/api/projects', body, async (made) => {
    say(`Made ${body.name}.`);
    await directoryChanged();
    await openProject(made.id);
  });
};

ACT.stackrenameproject = () => {
  const project = openProjectRow();
  if (project) show(renameProjectDialog({ project }));
};

ACT.stackrenamedproject = () => {
  const body = { name: valueOf('rp-name'), number: valueOf('rp-number') };
  return ask(`/api/projects/${C.project}/rename`, body, async () => {
    say(`Renamed the project ${body.name}.`);
    await directoryChanged();
  });
};

ACT.stackbinproject = () => {
  const project = openProjectRow();
  if (project) show(binProjectDialog({ project }));
};

ACT.stackbinprojectyes = () => {
  const name = openProjectRow()?.name ?? '';
  return ask(`/api/projects/${C.project}/bin`, {}, async () => {
    say(`Moved ${name} to the bin.`);
    await directoryChanged();
  });
};

ACT.stackrestoreproject = async (button) => {
  if (asking) return;
  asking = true;
  button.disabled = true;
  try {
    await post(`/api/projects/${button.dataset.a}/restore`, {});
    say('Restored the project.');
  } catch (error) {
    say(error.message);
  } finally {
    asking = false;
    button.disabled = false;
  }
  await directoryChanged();
};

// --- A team's models: the team's ---

/** The starter templates, read once. */
let templates = null;

ACT.stacknewmodel = async (button) => {
  const team = C.data?.teams.find((t) => t.id === button.dataset.team);
  if (!team) return;
  try {
    templates ??= await api('/api/templates');
  } catch (error) {
    say(error.message);
    return;
  }
  show(newModelDialog({ team, templates }));
};

ACT.stackmakemodel = (button) => {
  const team = button.dataset.team ?? $('#dlg-f [data-act="stackmakemodel"]')?.dataset.team;
  const name = valueOf('nm-name');
  const body = { name, package: valueOf('nm-package') || (name && `${name} package`), template: valueOf('nm-template') };
  return ask(`/api/projects/${C.project}/teams/${team}/models`, body, async (made) => {
    await foldersChanged();
    const model = C.models.get(made.id);
    if (model) await openModel(team, model);
    say(`Made ${name}.`);
    if (S.screen !== 'plan' && S.screen !== '3d') go(`plan:${S.view}`);
    else refresh();
  });
};

/** A model of the open project's WIP folders. */
const wipModel = (id) => C.models.get(id);

ACT.stackrenamemodel = (button) => {
  const model = wipModel(button.dataset.a);
  if (model) show(renameModelDialog({ model }));
};

ACT.stackrenamedmodel = (button) => {
  const id = button.dataset.a ?? $('#dlg-f [data-act="stackrenamedmodel"]')?.dataset.a;
  const body = { name: valueOf('rm-name'), package: valueOf('rm-package') };
  return ask(`/api/projects/${C.project}/models/${id}/rename`, body, async () => {
    say(`Renamed the model ${body.name}.`);
    await foldersChanged();
    refresh();
  });
};

ACT.stackdeletemodel = (button) => {
  const model = wipModel(button.dataset.a);
  if (model) show(deleteModelDialog({ model }));
};

ACT.stackdeletemodelyes = (button) => {
  const id = button.dataset.a;
  const name = wipModel(id)?.name ?? '';
  return ask(`/api/projects/${C.project}/models/${id}/delete`, {}, async () => {
    say(`Moved ${name} to the bin.`);
    await foldersChanged();
  });
};

ACT.stackrestoremodel = async (button) => {
  if (asking) return;
  asking = true;
  button.disabled = true;
  try {
    await post(`/api/projects/${C.project}/models/${button.dataset.a}/restore`, {});
    say('Restored the model.');
  } catch (error) {
    say(error.message);
  } finally {
    asking = false;
    button.disabled = false;
  }
  await foldersChanged();
};
