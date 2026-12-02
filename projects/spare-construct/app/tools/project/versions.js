// Tool: versions of the open model, in a dialog (Manage, Versions) and a banner over a version
// that is open (job 19.1, piece A123; crates/construct-versions).
//
// A version is a point in the project's log: the model as every entry up to and including its
// number made it. The server lists a model's versions (who made each, when by the log's own time,
// its comment, whether a person named it or the log's rhythm marked it, its log number) and opens
// any one: the model rebuilt as of that point by the server's own regenerator, with each element's
// parameters as they were. This page keeps no version and works out nothing: it asks the server
// and shows what it says.
//
// Save a version is the command `version.save` with a comment, through the log like any edit, so
// everyone on the model sees it listed at once; the automatic versions are set by `version.settings`
// (a quiet gap in minutes, a count of edits; 0 turns a rule off) and are the project's. A refusal
// is the server's words under what was asked.
//
// Opening a version shows it the way a package is shown, read-only, with no model open: the plan
// and its elements as they were, the properties of an element as they were, and nothing that can
// be changed. No tool can be chosen while one is open, and every way of changing it refuses in the
// version's words whatever the tool would have said (core/state.js: refuse, versionWords;
// core/channel.js: edit), and Back to the live model, in the banner, opens the model again.
//
// The server builds a version when it is asked for, from the log, and that can take a while for a
// long log. The page says so while it waits (the version's row in the dialog, and a toast), asks for
// one version at a time (a second Open while one is being built is the same wait, not another
// rebuild), and draws the answer only if the page is still where it asked: an answer that comes
// after another model was opened is ignored.
//
// The dialog lists the newest versions and shows older ones a page at a time ("Show older versions"). A list read again because
// somebody saved a version or made an edit keeps every page it showed: it reads the newest page and then the older ones as far as
// the oldest row shown, and a page of older versions that is on its way is read before it. The reads go one after another, so each
// starts from what the one before it left shown.

import { register } from '../../core/registry.js';
import { C, api, modelUrl, say, versionName, versionWords } from '../../core/state.js';
import { edit } from '../../core/channel.js';
import { openFixed, openModel, showPlan } from '../../core/open.js';

C.versionList = null; // { model, settings, versions, next, skipped }: the live model's versions as the server lists them, as many pages as are shown
C.opening = null; // { seq }: the version this page has asked the server to build and is waiting for
const asked = { save: '', settings: '' }; // the server's reason a save or a setting was turned back
let session = 0; // goes up each time the dialog is opened afresh or its model is forgotten, so a read of the last one is not drawn
let queue = Promise.resolve(); // the reads of the list, one after another: a read starts from what the one before it left shown
let timer = null;
let guarded = false;
let saving = false; // a save has been sent and not answered: pressing Save again meanwhile would save the version twice
let backing = false; // the way back is being opened: a second press is the same wait

/** The live model the versions are of: the open one, or the one the open version is of. */
const liveModel = () => C.model ?? C.version?.model ?? null;

const dialogOpen = () => Boolean($('#stack-versions')) && !$('#dlg').hidden;
const when = (ms) => new Date(ms).toLocaleString();

/** What a version is called in the list: its comment, or how the log marked it. */
function title(version) {
  if (version.kind === 'named') return version.comment;
  return version.why === 'gap' ? 'Automatic: where work paused' : 'Automatic: after a run of edits';
}

function rowHtml(version) {
  const seq = String(version.seq);
  const open = C.version?.seq === version.seq;
  const why = version.why ? ` data-why="${esc(version.why)}"` : '';
  let html = `<li data-version="${seq}" data-kind="${esc(version.kind)}"${why}>`;
  html += `<span class="grow"><b data-version-title>${esc(title(version))}</b><br>`;
  html += `<span class="small muted" data-version-by>${esc(version.by_name)}</span>`;
  html += `<span class="small muted">, ${esc(when(version.at_ms))}, log entry ${esc(seq)}</span></span>`;
  if (open) html += '<span class="st info" data-version-open>Open now</span>';
  else if (C.opening?.seq === version.seq) html += '<span class="st info" role="status" data-version-building>Building the version…</span>';
  else html += `<button class="btn sm" data-act="stackversionopen" data-a="${seq}" aria-label="Open the version ${esc(title(version))}"${C.opening ? ' disabled' : ''}>Open</button>`;
  return `${html}</li>`;
}

function listHtml() {
  const list = C.versionList;
  if (!list) return '<p class="small faint">Loading.</p>';
  if (!list.versions.length && !list.skipped) return '<p class="small faint" data-versions-none>This model has no versions yet.</p>';
  let html = '';
  if (list.versions.length) html += `<ul class="list" data-versions-count="${list.versions.length}">${list.versions.map(rowHtml).join('')}</ul>`;
  if (list.next) html += `<div class="pad"><button class="btn sm" data-act="stackversionsmore" data-a="${esc(list.next)}">Show older versions</button></div>`;
  if (list.skipped) html += `<p class="small faint" data-versions-skipped>${esc(list.skipped)} ${list.skipped === 1 ? 'row' : 'rows'} of this model’s versions could not be read and ${list.skipped === 1 ? 'is' : 'are'} not listed.</p>`;
  return html;
}

/** Draws the list again where it stands in the dialog, if the dialog is open. */
function showList() {
  const slot = $('#stack-versions [data-versions-list]');
  if (slot) slot.innerHTML = listHtml();
}

/** The part of the dialog that is typed into: drawn when it opens, never over what a person is typing. */
function formHtml() {
  const live = Boolean(C.model);
  const off = live ? '' : ' disabled';
  const settings = C.versionList?.settings;
  let html = '<p class="small muted">A version is the model as it stood at one moment, kept in the project’s log. Save one with a comment, as you would a sync. The log also marks one when work in a model pauses and after a run of edits. Open one to look at the model as it was; nothing in it can be changed, and Back to the live model returns you.</p>';
  if (!live) html += `<p class="note small" data-versions-fixed>${esc(versionWords())}</p>`;
  html += '<div class="stack-line">';
  html += `<input class="inp" data-enter="stackversionsave" data-key="version-comment" maxlength="200" placeholder="What is this version for?" aria-label="Comment for the version to save"${off}>`;
  html += `<button class="btn pri sm" data-act="stackversionsave" data-key="version-save"${off}>Save a version</button></div>`;
  html += '<div data-versions-problem="save"></div>';
  html += '<h3 class="mt2">Automatic versions</h3>';
  html += '<div class="stack-line">';
  html += `<label class="small">After <input class="inp" type="number" min="0" max="10000" step="1" data-key="version-count" value="${esc(settings?.count ?? '')}" aria-label="Edits between automatic versions"${off}> edits</label>`;
  html += `<label class="small">or <input class="inp" type="number" min="0" max="1440" step="1" data-key="version-gap" value="${esc(settings?.gap_minutes ?? '')}" aria-label="Quiet minutes before an automatic version"${off}> quiet minutes</label>`;
  html += `<button class="btn sm" data-act="stackversionsettings" data-key="version-settings"${off}>Set</button></div>`;
  html += '<p class="small faint">The same for every model of the project. 0 turns a rule off.</p>';
  html += '<div data-versions-problem="settings"></div>';
  html += '<h3 class="mt2">Versions</h3><div data-versions-list></div>';
  return html;
}

function showProblems() {
  for (const where of Object.keys(asked)) {
    const slot = $(`#stack-versions [data-versions-problem="${where}"]`);
    if (slot) slot.innerHTML = asked[where] ? `<div class="note bad small" role="alert" data-problem="version-${where}">${esc(asked[where])}</div>` : '';
  }
}

/** Runs a read of the list after the ones asked for before it: each starts from the rows the one before it left shown, so a page
 *  of older versions that is on its way and a list read again for a new version both end up in what is shown. */
function inOrder(work) {
  const run = queue.then(work);
  queue = run.catch(() => {});
  return run;
}

/** The newest page of the model's versions, and as many older pages as it takes to reach the version `reach` (the oldest one shown),
 *  so that a list read again shows every row it showed and the new ones. Each page is the server's own, so `skipped` is their sum. */
async function readVersions(model, reach, alive) {
  let list = await api(`${modelUrl(model.id)}/versions`);
  while (alive() && list.next && reach !== undefined && list.versions.at(-1).seq > reach) {
    const older = await api(`${modelUrl(model.id)}/versions?before=${list.next}`);
    list = { ...list, versions: [...list.versions, ...older.versions], next: older.next, skipped: list.skipped + older.skipped };
  }
  return list;
}

/** Reads the live model's versions and draws the list (and the form, the first time). A list that is read again keeps the older pages
 *  it showed; one read for a dialog that has just been opened starts with the newest page. */
function loadVersions(first = false) {
  const model = liveModel();
  if (!model || !dialogOpen()) return Promise.resolve();
  if (first) session += 1;
  const mine = session;
  return inOrder(async () => {
    const alive = () => session === mine && liveModel()?.id === model.id && dialogOpen();
    if (!alive()) return;
    const shown = first || C.versionList?.model !== model.id ? null : C.versionList;
    let list;
    try {
      list = await readVersions(model, shown?.versions.at(-1)?.seq, alive);
    } catch (error) {
      if (alive()) $('#stack-versions').innerHTML = `<p class="note bad small" role="alert">${esc(error.message)}</p>`;
      return;
    }
    if (!alive()) return;
    C.versionList = { model: model.id, ...list };
    if (first || !$('#stack-versions [data-versions-list]')) {
      $('#stack-versions').innerHTML = formHtml();
      showProblems();
    }
    showList();
  });
}

/** The next page of older versions, added under the ones shown. The number on the button is the one this page began at: a press
 *  of a button that has been answered since (a second press, or a list read again that went on past it) is ignored. */
ACT.stackversionsmore = (button) => {
  const model = liveModel();
  if (!model || C.versionList?.model !== model.id) return undefined;
  const mine = session;
  const asking = Number(button.dataset.a);
  return inOrder(async () => {
    const alive = () => session === mine && liveModel()?.id === model.id && dialogOpen();
    const shown = C.versionList;
    if (!alive() || shown?.model !== model.id || shown.next !== asking) return;
    let older;
    try {
      older = await api(`${modelUrl(model.id)}/versions?before=${asking}`);
    } catch (error) {
      if (alive()) say(error.message);
      return;
    }
    if (!alive()) return;
    C.versionList = { ...shown, versions: [...shown.versions, ...older.versions], next: older.next, skipped: shown.skipped + older.skipped };
    showList();
  });
};

function openVersions() {
  if (!liveModel()) {
    say('Open a model in your team’s WIP first.');
    return;
  }
  asked.save = '';
  asked.settings = '';
  openDlg('Versions', '<div id="stack-versions" class="stack-manage"><p class="small faint">Loading.</p></div>', '<button class="btn" data-act="dgclose">Close</button>');
  loadVersions(true);
}

ACT.stackversions = () => openVersions();

ACT.stackversionsave = () => {
  const box = $('#stack-versions [data-key="version-comment"]');
  if (!box) return;
  if (saving) return;
  asked.save = '';
  showProblems();
  saving = true;
  // The server checks the words; a refusal comes back as a failure. A save that was not sent (edit gives 0) is not waited for.
  if (!edit('version.save', { comment: box.value })) saving = false;
};

ACT.stackversionsettings = () => {
  const count = $('#stack-versions [data-key="version-count"]');
  const gap = $('#stack-versions [data-key="version-gap"]');
  if (!count || !gap) return;
  asked.settings = '';
  showProblems();
  const number = (box) => (box.value.trim() === '' ? null : Number(box.value));
  edit('version.settings', { gap_minutes: number(gap), count: number(count) });
};

/** While a version is open no tool can be chosen, by the ribbon, the command search or a key: every way of choosing one goes through
 *  ACT.tool or ACT.dtool, and the page says why in the version's words and goes on with the tool it had. So no tool's own
 *  refusals can come up in a version, whatever words it chose for them. Put on when the first version is opened, so that it is
 *  outside every tool's own ACT.tool (they have all been put on by then). */
function guardTools() {
  if (guarded) return;
  guarded = true;
  for (const name of ['tool', 'dtool']) {
    const choose = ACT[name];
    ACT[name] = (...args) => {
      if (!C.version) return choose(...args);
      say(versionWords());
      return undefined;
    };
  }
}

/** Opens a version: the server rebuilds the model as of its point and the page shows it, read-only. */
async function openVersion(seq) {
  const model = liveModel();
  const team = C.team ?? C.version?.team;
  if (!model || C.opening) return; // one at a time: a second Open while one is being built is the same wait
  const asking = { seq };
  C.opening = asking;
  const waiting = () => C.opening === asking; // false once the page has gone to another model, or a package, meanwhile
  guardTools();
  showList();
  say('Building the version: the server rebuilds the model from the project’s log, which takes a moment.');
  let file;
  try {
    file = await api(`${modelUrl(model.id)}/versions/${seq}/file`);
  } catch (error) {
    if (waiting()) {
      C.opening = null;
      showList();
      say(error.message);
    }
    return;
  }
  // An answer that comes after the page went to another model is the page's no longer: it opens nothing.
  if (!waiting() || liveModel()?.id !== model.id) return;
  C.opening = null;
  ACT.seltool(); // no tool stays chosen in a version
  openFixed(file);
  C.version = { ...file.version, model, team, elements: file.elements.length };
  closeDlg();
  showPlan();
  say(`${versionName(C.version)}: ${file.elements.length} elements, as they were.`);
}

ACT.stackversionopen = (button) => openVersion(Number(button.dataset.a));

/** Back to the live model: it opens again, as when a person switches to it. */
ACT.stackversionback = async () => {
  if (!C.version || backing) return;
  backing = true;
  const { model, team } = C.version;
  try {
    await openModel(team, model);
    showPlan();
  } finally {
    backing = false;
  }
};

// Delete does nothing to a version, and says why.
const deleteSelected = ACT.stackdelete;
ACT.stackdelete = (...args) => {
  if (!C.version) return deleteSelected(...args);
  if (S.sel) say(versionWords());
  return undefined;
};

/** The banner over the plan while a version is open: which one, and the way back. */
function banner() {
  const version = C.version;
  if (!version) return '';
  const which = version.kind === 'named'
    ? `Version “${version.comment}”, saved by ${version.by_name} on ${when(version.at_ms)}.`
    : `Automatic version of ${when(version.at_ms)}, as ${version.by_name} left the model.`;
  const text = `${which} You are looking at the model as it was: nothing in it can be changed.`;
  return `<div class="stack-version-note" role="status" data-version-banner><span data-version-text>${esc(text)}</span>` +
    '<button class="btn pri sm" data-act="stackversionback">Back to the live model</button></div>';
}

/** An entry of the log for the open model: a version saved or the settings changed, or any edit that may make an automatic one. */
function logged(entry) {
  if (entry.cmd === 'version.save' && entry.client === C.client) saving = false;
  if (!dialogOpen() || /^element\.(claim|release)$/.test(entry.cmd)) return;
  if (entry.cmd === 'version.save' && entry.client === C.client) {
    const box = $('#stack-versions [data-key="version-comment"]');
    if (box) box.value = '';
  }
  clearTimeout(timer);
  timer = setTimeout(loadVersions, 200);
}

/** A save or a setting this page sent was turned back: the server's words, under what was asked. */
function turnedBack(failure) {
  const where = { 'refused.version.save': 'save', 'refused.version.settings': 'settings' }[failure.code];
  if (!where) return;
  if (where === 'save') saving = false;
  asked[where] = failure.words;
  showProblems();
}

const style = document.createElement('style');
// The banner stands over the corner of the plan and takes no click of its own, so the part of the
// drawing under it can still be picked; only its button does.
style.textContent =
  '.stack-version-note{position:absolute;left:8px;top:8px;z-index:2;display:flex;flex-wrap:wrap;align-items:center;gap:8px;max-width:min(60%,560px);padding:4px 8px;font-size:12px;color:var(--ink);background:var(--page);border:1px solid var(--ink-2);pointer-events:none}' +
  '.stack-version-note .btn{pointer-events:auto}';
document.head.append(style);

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.ribbons({
  id: 'versions',
  order: 1060,
  ribbon: (config) => {
    config.tabs.find((tab) => tab.id === 'man')?.panels.push({
      label: 'Versions',
      items: [
        { label: 'Versions', icon: 'history', act: 'stackversions', tip: 'Save a version of this model with a comment, set when the log marks one by itself, and open any version to look at the model as it was.', disabled: !liveModel() },
      ],
    });
  },
});
register.layers({ id: 'versions', order: 15, note: () => banner() });
register.logs({ id: 'versions', order: 85, entry: (entry) => logged(entry) });
register.failures({ id: 'versions', order: 30, failure: (failure) => turnedBack(failure) });
// What a model forgotten leaves: the list, and any version still being built for it (its answer is not wanted any more).
register.models({ id: 'versions', order: 95, forget: () => { C.versionList = null; C.opening = null; saving = false; session += 1; } });
