// Projects and models in the project browser, as markup (plan job 26.1): what an administrator is
// offered for a hub's projects (a new one, renaming or renumbering the open one, putting it in the
// bin, and the hub's bin with each project's Restore), what a team offers for its models (a new
// one in its WIP folder, renaming one, putting one in the team's bin, and the bin with Restore),
// and the dialogs those open. No state and no requests: core/files.js asks the server and draws
// these; server/tests/browser/check_files_screens.mjs reads them in Node.

/** Who put something in the bin, and when, in a few words. */
function binnedBy(binned) {
  if (!binned) return '';
  const when = new Date(binned.at_ms).toLocaleString();
  return `Put in the bin by ${esc(binned.by)}, ${esc(when)}`;
}

/** A project's name with its number before it, as the browser lists it. */
export function projectLabel(project) {
  return project.number ? `${project.number} ${project.name}` : project.name;
}

/**
 * The browser's head: the open project's name, number and hub, and, for an administrator, renaming
 * it and putting it in the bin.
 */
export function projectHeadHtml({ project, hubName, administrator }) {
  const name = project?.name || 'No project';
  const number = project?.number ? `<div class="small faint" data-project-number>${esc(project.number)}</div>` : '';
  const acts =
    administrator && project
      ? '<div class="stack-acts"><button class="btn sm" data-act="stackrenameproject">Rename</button> <button class="btn sm" data-act="stackbinproject">Move to bin</button></div>'
      : '';
  return `<div class="pad stack-head"><div class="lbl">Project</div><b>${esc(name)}</b>${number}<div class="small faint">${esc(hubName || '')}</div>${acts}</div>`;
}

/**
 * What the Projects group shows after the projects: for an administrator in a hub, New project,
 * and the hub's projects in the bin, each with who put it there and Restore.
 */
export function projectsMoreHtml({ administrator, inHub, binned = [] }) {
  if (!administrator || !inHub) return '';
  let html = '<div class="pad"><button class="btn sm" data-act="stacknewproject">New project</button></div>';
  if (binned.length) {
    html += '<div class="sub">Bin</div>';
    for (const project of binned) {
      html +=
        `<div class="stack-row" data-binned-project="${esc(project.id)}"><span class="grow small">${esc(projectLabel(project))}` +
        `<br><span class="faint">${binnedBy(project.binned)}</span></span>` +
        `<button class="btn sm" data-act="stackrestoreproject" data-a="${esc(project.id)}">Restore</button></div>`;
    }
  }
  return html;
}

const FOLDERS = { wip: 'WIP', shared: 'Shared', consumed: 'Consumed', bin: 'Bin' };

/** A folder's line; a team's own WIP folder offers New model. */
export function folderHtml(team, folder) {
  const line = `<div class="stack-folder" data-folder="${esc(team.id)}/${folder.kind}">${FOLDERS[folder.kind]}</div>`;
  if (folder.kind !== 'wip' || !team.member) return line;
  return `<div class="stack-row">${line}<button class="btn sm" data-act="stacknewmodel" data-team="${esc(team.id)}">New model</button></div>`;
}

/** What a model of a team's WIP folder offers besides opening it: Share, Rename and Delete. */
export function modelActsHtml(team, model) {
  const on = `data-a="${esc(model.id)}" data-team="${esc(team.id)}"`;
  return (
    `<button class="btn sm" data-act="stackshare" ${on}>Share</button>` +
    `<button class="btn sm" data-act="stackrenamemodel" ${on}>Rename</button>` +
    `<button class="btn sm" data-act="stackdeletemodel" ${on}>Delete</button>`
  );
}

/** A model in its team's bin: who put it there, and Restore. It doesn't open. */
export function binnedModelHtml(team, model) {
  return (
    `<div class="stack-row" data-binned-model="${esc(model.id)}"><span class="grow small">${esc(model.name)}` +
    `<br><span class="faint">${binnedBy(model.binned)}</span></span>` +
    `<button class="btn sm" data-act="stackrestoremodel" data-a="${esc(model.id)}" data-team="${esc(team.id)}">Restore</button></div>`
  );
}

/** A button's attributes while its request is out: it waits, and says so. */
const WAIT = ' disabled aria-busy="true"';

function field(label, key, value = '', attrs = '') {
  return `<label class="fld"><span>${esc(label)}</span><input class="inp" data-key="${esc(key)}" value="${esc(value)}" autocomplete="off" ${attrs}></label>`;
}

/** Where a dialog's refusal shows. */
function problemLine(problem) {
  return `<div class="note bad small" role="alert" data-problem="dialog"${problem ? '' : ' hidden'}>${esc(problem || '')}</div>`;
}

/** A dialog's foot: its button, waiting while its request is out, and Cancel. */
function foot(act, label, busy, attrs = '') {
  return `<button class="btn pri" data-act="${act}"${attrs}${busy ? WAIT : ''}>${esc(label)}</button><button class="btn" data-act="dgclose">Cancel</button>`;
}

/** New project in the open hub: its name, its number, and a first team its maker joins. */
export function newProjectDialog({ hubName, problem = '', busy = false }) {
  const body =
    `<p class="small">A new project in ${esc(hubName)}. You join it, and the first team, at once.</p>` +
    field('Name', 'np-name', '', 'data-enter="stackmakeproject"') +
    field('Number', 'np-number', '', 'data-enter="stackmakeproject"') +
    field('First team', 'np-team', 'Architecture', 'data-enter="stackmakeproject"') +
    problemLine(problem);
  return { title: 'New project', body, foot: foot('stackmakeproject', 'Make project', busy) };
}

/** Renaming or renumbering a project; an empty number takes it away. */
export function renameProjectDialog({ project, problem = '', busy = false }) {
  const body =
    field('Name', 'rp-name', project.name, 'data-enter="stackrenamedproject"') +
    field('Number', 'rp-number', project.number || '', 'data-enter="stackrenamedproject"') +
    problemLine(problem);
  return { title: 'Rename project', body, foot: foot('stackrenamedproject', 'Rename', busy) };
}

/** Putting a project in the bin, once confirmed. */
export function binProjectDialog({ project, problem = '', busy = false }) {
  const body =
    `<p>Move <b>${esc(projectLabel(project))}</b> to the bin? Nobody can open it, or anything in it, until an administrator restores it from the hub's bin.</p>` +
    problemLine(problem);
  return { title: 'Move project to bin', body, foot: foot('stackbinprojectyes', 'Move to bin', busy) };
}

/** A new model in a team's WIP folder: its name, the name of its packages, its starter template. */
export function newModelDialog({ team, templates, problem = '', busy = false }) {
  const options = templates.map((t) => `<option value="${esc(t.id)}">${esc(t.name)}</option>`).join('');
  const abouts = templates.map((t) => `<li><b>${esc(t.name)}</b>: ${esc(t.about)}</li>`).join('');
  const body =
    `<p class="small">A new model in ${esc(team.name)}’s WIP folder.</p>` +
    field('Name', 'nm-name', '', 'data-enter="stackmakemodel"') +
    field('Package name', 'nm-package', '', 'data-enter="stackmakemodel" placeholder="The name, then package"') +
    `<label class="fld"><span>Starter template</span><select class="inp" data-key="nm-template">${options}</select></label>` +
    `<ul class="small faint">${abouts}</ul>` +
    problemLine(problem);
  return { title: 'New model', body, foot: foot('stackmakemodel', 'Make model', busy, ` data-team="${esc(team.id)}"`) };
}

/** Renaming a model, and the packages it makes from now on. */
export function renameModelDialog({ model, problem = '', busy = false }) {
  const body =
    field('Name', 'rm-name', model.name, 'data-enter="stackrenamedmodel"') +
    field('Package name', 'rm-package', model.package, 'data-enter="stackrenamedmodel"') +
    problemLine(problem);
  return { title: 'Rename model', body, foot: foot('stackrenamedmodel', 'Rename', busy, ` data-a="${esc(model.id)}"`) };
}

/** Putting a model in its team's bin, once confirmed. */
export function deleteModelDialog({ model, problem = '', busy = false }) {
  const body =
    `<p>Move <b>${esc(model.name)}</b> to the bin? It closes for everyone, and anyone on its team can restore it from the team's bin.</p>` +
    problemLine(problem);
  return { title: 'Delete model', body, foot: foot('stackdeletemodelyes', 'Move to bin', busy, ` data-a="${esc(model.id)}"`) };
}
