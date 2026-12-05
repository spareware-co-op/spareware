// Projects and models in the project browser as markup (app/core/files-screens.js, plan job 26.1):
// what an administrator is offered for a hub's projects and its bin, what a team's member is offered
// for the team's models and its bin, and the dialogs those open, with a refusal in the dialog and a
// button that waits while its request is out. No browser needed; the routes these screens ask are the
// server's tests (tests/projects.rs, tests/models.rs), and the screens in use are the section "A new
// project and a model in it" of two_browsers.mjs.
//
//   node check_files_screens.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

// The page's own `esc` (demo/index.html), which the screens use as a global.
globalThis.esc = (s) =>
  String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

const here = dirname(fileURLToPath(import.meta.url));
const screens = await import(pathToFileURL(resolve(here, '../../../app/core/files-screens.js')).href);
const {
  binProjectDialog, binnedModelHtml, deleteModelDialog, folderHtml, modelActsHtml, newModelDialog, newProjectDialog,
  projectHeadHtml, projectLabel, projectsMoreHtml, renameModelDialog, renameProjectDialog,
} = screens;

/** The data-act of every button in `html`, in order. */
const acts = (html) => [...html.matchAll(/<button [^>]*data-act="([^"]*)"/g)].map((m) => m[1]);
/** The data-act of every button in `html` that waits (disabled, and busy for a reader), in order. */
const waitingActs = (html) => [...html.matchAll(/<button [^>]*data-act="([^"]*)"[^>]*>/g)].filter((m) => / disabled aria-busy="true"/.test(m[0])).map((m) => m[1]);
/** The value of the field of this key, or null when there is none. */
const valueOf = (html, key) => html.match(new RegExp(`<input [^>]*data-key="${key}" value="([^"]*)"`))?.[1] ?? null;
/** The dialog's refusal line: its words, and whether it is hidden. */
function problem(html) {
  const line = html.match(/<div class="note bad small" role="alert" data-problem="dialog"( hidden)?>(.*?)<\/div>/);
  assert.ok(line, 'every dialog has a refusal line');
  return { hidden: Boolean(line[1]), words: line[2] };
}

// --- A project's label and the browser's head ---

assert.equal(projectLabel({ name: 'Harbour Bridge', number: '24-017' }), '24-017 Harbour Bridge');
assert.equal(projectLabel({ name: 'Harbour Bridge', number: '' }), 'Harbour Bridge');
assert.equal(projectLabel({ name: 'Harbour Bridge' }), 'Harbour Bridge');

{
  const project = { id: 'p1', name: 'Pier <7>', number: '24-017' };
  const head = projectHeadHtml({ project, hubName: 'Central', administrator: true });
  // The name and number are the page's text, never its markup.
  assert.match(head, /<b>Pier &lt;7&gt;<\/b><div class="small faint" data-project-number>24-017<\/div><div class="small faint">Central<\/div>/);
  // An administrator renames the open project and puts it in the bin; anyone else is offered neither.
  assert.deepEqual(acts(head), ['stackrenameproject', 'stackbinproject']);
  assert.deepEqual(acts(projectHeadHtml({ project, hubName: 'Central', administrator: false })), []);
  // A project without a number shows none; no project open offers nothing to rename.
  assert.doesNotMatch(projectHeadHtml({ project: { id: 'p1', name: 'Pier' }, hubName: 'Central', administrator: true }), /data-project-number/);
  const none = projectHeadHtml({ project: undefined, hubName: 'Central', administrator: true });
  assert.match(none, /<b>No project<\/b>/);
  assert.deepEqual(acts(none), []);
}

// --- New project, and the hub's bin ---

{
  const binned = [{ id: 'p9', name: 'Old <pier>', number: '19-002', binned: { by: 'Ada', at_ms: 0 } }];
  // Only an administrator in a hub makes a project or sees the bin.
  assert.equal(projectsMoreHtml({ administrator: false, inHub: true, binned }), '');
  assert.equal(projectsMoreHtml({ administrator: true, inHub: false, binned }), '');
  const more = projectsMoreHtml({ administrator: true, inHub: true, binned });
  assert.deepEqual(acts(more), ['stacknewproject', 'stackrestoreproject']);
  // Each binned project shows its number and name, who put it there, and Restore for that project.
  assert.match(more, /<div class="sub">Bin<\/div><div class="stack-row" data-binned-project="p9"><span class="grow small">19-002 Old &lt;pier&gt;<br><span class="faint">Put in the bin by Ada, /);
  assert.match(more, /data-act="stackrestoreproject" data-a="p9">Restore</);
  // An empty bin isn't shown, and nor is one an older server didn't send.
  for (const empty of [[], undefined]) {
    const html = projectsMoreHtml({ administrator: true, inHub: true, binned: empty });
    assert.deepEqual(acts(html), ['stacknewproject']);
    assert.doesNotMatch(html, /Bin/);
  }
}

// --- Folders, a team's models and its bin ---

{
  const team = { id: 't1', name: 'Architecture', member: true };
  const outsider = { id: 't2', name: 'Structure', member: false };
  // A member's WIP folder offers New model for that team; no other folder does, nor another team's WIP.
  assert.match(folderHtml(team, { kind: 'wip' }), /<div class="stack-folder" data-folder="t1\/wip">WIP<\/div><button class="btn sm" data-act="stacknewmodel" data-team="t1">New model<\/button>/);
  for (const kind of ['shared', 'consumed', 'bin']) assert.deepEqual(acts(folderHtml(team, { kind })), []);
  assert.deepEqual(acts(folderHtml(outsider, { kind: 'wip' })), []);
  assert.match(folderHtml(team, { kind: 'bin' }), /data-folder="t1\/bin">Bin</);
  // A WIP model offers Share, Rename and Delete, each for that model of that team.
  const model = { id: 'm1', name: 'Tower', package: 'Tower package' };
  const html = modelActsHtml(team, model);
  assert.deepEqual(acts(html), ['stackshare', 'stackrenamemodel', 'stackdeletemodel']);
  assert.equal([...html.matchAll(/data-a="m1" data-team="t1"/g)].length, 3);
  // A binned model doesn't open: it shows who put it there, and Restore.
  const binned = binnedModelHtml(team, { id: 'm2', name: 'Old <tower>', binned: { by: 'Bo <B>', at_ms: 0 } });
  assert.deepEqual(acts(binned), ['stackrestoremodel']);
  assert.match(binned, /data-binned-model="m2"><span class="grow small">Old &lt;tower&gt;<br><span class="faint">Put in the bin by Bo &lt;B&gt;, /);
  assert.match(binned, /data-act="stackrestoremodel" data-a="m2" data-team="t1">Restore</);
  assert.doesNotMatch(binned, /stackmodel"/);
}

// --- The dialogs ---

{
  const made = newProjectDialog({ hubName: 'Central <hub>' });
  assert.equal(made.title, 'New project');
  assert.match(made.body, /A new project in Central &lt;hub&gt;\./);
  // Name, number and a first team, which starts as Architecture; Enter in any makes the project.
  assert.equal(valueOf(made.body, 'np-name'), '');
  assert.equal(valueOf(made.body, 'np-number'), '');
  assert.equal(valueOf(made.body, 'np-team'), 'Architecture');
  assert.equal([...made.body.matchAll(/data-enter="stackmakeproject"/g)].length, 3);
  assert.deepEqual(acts(made.foot), ['stackmakeproject', 'dgclose']);
  assert.deepEqual(problem(made.body), { hidden: true, words: '' });
  assert.deepEqual(waitingActs(made.foot), []);
  // A refusal shows in the dialog, as text; the button waits while its request is out.
  const refused = newProjectDialog({ hubName: 'Central', problem: 'This hub has a project named <X> already.', busy: true });
  assert.deepEqual(problem(refused.body), { hidden: false, words: 'This hub has a project named &lt;X&gt; already.' });
  assert.deepEqual(waitingActs(refused.foot), ['stackmakeproject']);
}

{
  const project = { id: 'p1', name: 'Pier "7"', number: '24-017' };
  const renaming = renameProjectDialog({ project });
  assert.equal(valueOf(renaming.body, 'rp-name'), 'Pier &quot;7&quot;');
  assert.equal(valueOf(renaming.body, 'rp-number'), '24-017');
  assert.equal(valueOf(renameProjectDialog({ project: { id: 'p1', name: 'Pier' } }).body, 'rp-number'), '');
  assert.deepEqual(acts(renaming.foot), ['stackrenamedproject', 'dgclose']);
  assert.deepEqual(waitingActs(renameProjectDialog({ project, busy: true }).foot), ['stackrenamedproject']);

  const binning = binProjectDialog({ project });
  assert.match(binning.body, /Move <b>24-017 Pier &quot;7&quot;<\/b> to the bin\?/);
  assert.deepEqual(acts(binning.foot), ['stackbinprojectyes', 'dgclose']);
  assert.deepEqual(problem(binProjectDialog({ project, problem: 'No.' }).body), { hidden: false, words: 'No.' });
}

{
  const team = { id: 't1', name: 'Architecture <A>', member: true };
  const templates = [
    { id: 'architectural', name: 'Architectural', about: 'Two levels <and> views.' },
    { id: 'none', name: 'No template', about: 'Nothing at all.' },
  ];
  const making = newModelDialog({ team, templates });
  assert.match(making.body, /A new model in Architecture &lt;A&gt;’s WIP folder\./);
  assert.equal(valueOf(making.body, 'nm-name'), '');
  assert.equal(valueOf(making.body, 'nm-package'), '');
  // The templates in the server's order, the first chosen; each says what it holds.
  const options = [...making.body.matchAll(/<option value="([^"]*)">([^<]*)<\/option>/g)].map((m) => [m[1], m[2]]);
  assert.deepEqual(options, [['architectural', 'Architectural'], ['none', 'No template']]);
  assert.match(making.body, /<li><b>Architectural<\/b>: Two levels &lt;and&gt; views\.<\/li>/);
  // The button makes the model in that team.
  assert.match(making.foot, /data-act="stackmakemodel" data-team="t1">Make model</);
  assert.deepEqual(waitingActs(newModelDialog({ team, templates, busy: true }).foot), ['stackmakemodel']);

  const model = { id: 'm1', name: 'Tower', package: 'Tower <package>' };
  const renaming = renameModelDialog({ model });
  assert.equal(valueOf(renaming.body, 'rm-name'), 'Tower');
  assert.equal(valueOf(renaming.body, 'rm-package'), 'Tower &lt;package&gt;');
  assert.match(renaming.foot, /data-act="stackrenamedmodel" data-a="m1">Rename</);

  const deleting = deleteModelDialog({ model });
  assert.match(deleting.body, /Move <b>Tower<\/b> to the bin\?/);
  assert.match(deleting.foot, /data-act="stackdeletemodelyes" data-a="m1">Move to bin</);
  assert.deepEqual(problem(deleteModelDialog({ model, problem: 'Gone.', busy: true }).body), { hidden: false, words: 'Gone.' });
  assert.deepEqual(waitingActs(deleteModelDialog({ model, busy: true }).foot), ['stackdeletemodelyes']);
}

console.log('check_files_screens: ok');
