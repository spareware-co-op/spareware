// Tool: the model's warnings, in the browser and the status bar.

import { provide } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, api, modelUrl, spent } from '../../core/state.js';
import { drawBrowser } from '../../core/browser.js';
import { plural } from '../../core/problems.js';

// --- Views ---
// --- Warnings ---
// The problems the model holds (construct-warnings, A2-F7): the server works the list out of the
// document each time it is asked, so this page keeps no rules and no copy of one. It reads the
// list when a model opens and again after every entry of the log that changes the model, an undo
// and a redo included, whoever made it, so the count in the status bar and the list in the project
// browser are never stale. Choosing a warning selects the element it names, the way any list in
// the page does; a warning of two walls offers each.

C.warnings = null; // the open model's warnings as the server lists them; null until they come
C.warnSeq = 0; // goes up with each read, so an old answer is not kept
C.warnTimer = null; // the timer of the read that is due, or null when none is
C.warnReading = false; // a read is on its way: there is never a second, so edits cannot pile reads up on the server
C.warnAgain = false; // an entry came while it was, or it failed: one more read follows it
C.warnFailed = 0; // reads in a row that failed; one more is tried, then the page waits for the next entry
C.warnLimitMs = 20000; // a read that has not answered by then is given up (its request is aborted) and tried again
C.warnRun = 0; // goes up when the open model is left, so a read that outlives it changes nothing
C.warnAbort = null; // aborts the read on its way
C.warnEntries = 0; // entries that asked for a read, so the browser test can tell one entry from two
C.warnReads = []; // every read this page made: { at, end, ok }, end null while it is on its way (the browser test reads it)
const RETRY_MS = 1000;
const RETRIES = 1;

/** True when no read is on its way or due. */
C.warningsSettled = () => !C.warnReading && !C.warnAgain && C.warnTimer === null;

function readLater(ms) {
  clearTimeout(C.warnTimer);
  C.warnTimer = setTimeout(() => {
    C.warnTimer = null;
    loadWarnings();
  }, ms);
}

/** The open model is left: the read on its way is aborted and what the page held of reading is reset. */
function forgetWarnings() {
  C.warnRun += 1;
  C.warnAbort?.abort();
  C.warnAbort = null;
  clearTimeout(C.warnTimer);
  C.warnTimer = null;
  C.warnReading = false;
  C.warnAgain = false;
  C.warnFailed = 0;
  C.warnSeq += 1;
  C.warnings = null;
}

/**
 * Reads the model's warnings and draws the count and the list. The server works the whole document
 * out for each read, so one runs at a time: under load, reads started on every pause in the edits
 * piled up behind each other, each slower than the last, and held back the edits arriving beside them.
 * A read that fails or does not answer in time (`C.warnLimitMs`) frees the page to read again: once
 * more after a second, then never until the next entry, so a server that is down is not asked in a loop.
 */
async function loadWarnings() {
  if (!C.model) return;
  if (C.warnReading) {
    C.warnAgain = true;
    return;
  }
  C.warnReading = true;
  const run = C.warnRun;
  let answered = false;
  try {
    answered = await readWarnings();
  } finally {
    if (run === C.warnRun) {
      C.warnReading = false;
      if (answered) C.warnFailed = 0;
      else if (C.warnFailed < RETRIES) {
        C.warnFailed += 1;
        C.warnAgain = true;
      }
      if (C.warnAgain) {
        C.warnAgain = false;
        readLater(answered ? 100 : RETRY_MS);
      }
    }
  }
}

/** True when the read is over with nothing owed: answered, or no longer wanted; false when it failed. */
async function readWarnings() {
  if (!C.model) return true;
  const model = C.model.id;
  C.warnSeq += 1;
  const seq = C.warnSeq;
  const control = new AbortController();
  C.warnAbort = control;
  const timer = setTimeout(() => control.abort(), C.warnLimitMs);
  const read = { at: Date.now(), end: null, ok: false };
  C.warnReads.push(read);
  let answer;
  try {
    answer = await api(`${modelUrl(model)}/warnings`, { signal: control.signal });
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
    read.end = Date.now();
    if (C.warnAbort === control) C.warnAbort = null;
  }
  // An abort while the answer's body was being read comes back from api() as an empty answer: that
  // is a failed read, and the list shown stays as it was.
  if (control.signal.aborted || !Array.isArray(answer?.warnings)) return false;
  read.ok = true;
  if (C.model?.id !== model || seq !== C.warnSeq) return true;
  const same = JSON.stringify(C.warnings) === JSON.stringify(answer.warnings);
  C.warnings = answer.warnings;
  if (same) return true;
  spent('warnings-draw', () => {
    statusBar();
    // Only the Warnings part is drawn again, never the whole browser: a person may be typing in it.
    const part = $('#browser [data-warnings]');
    if (part) part.innerHTML = warningsList();
    else drawBrowser();
  });
  return true;
}

/** An entry of the log arrived for the open model: read the list again once the entries arriving together have come. */
function warningsChanged(entry) {
  if (/^element\.(claim|release)$/.test(entry.cmd)) return;
  C.warnFailed = 0;
  C.warnEntries += 1;
  readLater(100);
}

/** The count, always in the status bar: a button that shows the list. */
function warningsCount() {
  if (!C.model) return '';
  const n = C.warnings?.length;
  const words = n === undefined ? 'Warnings' : n === 0 ? 'No warnings' : plural(n, 'warning');
  return `<button id="st-warnings" data-act="warnlist" data-count="${n ?? ''}">${ic('warn', 'sm')}${esc(words)}</button><span class="sep"></span>`;
}

const SEVERITY = { notice: 'Notice', warning: 'Warning', error: 'Error' };

/** The project browser's Warnings part: each warning with how serious it is and its sentence. */
function warningsList() {
  if (!C.warnings) return '<p class="pad small faint">Loading.</p>';
  if (!C.warnings.length) return '<p class="pad small faint" data-warnings-empty>No warnings: nothing in this model needs a look.</p>';
  let html = '';
  for (const w of C.warnings) {
    html += `<div class="stack-warning" data-warning="${esc(w.identity)}" data-severity="${esc(w.severity)}" data-kind="${esc(w.kind)}">`;
    html += `<button class="leaf" data-act="stackwarning" data-a="${esc(w.elements[0])}">${ic('warn', 'sm')}<span><b>${esc(SEVERITY[w.severity] || w.severity)}</b>: ${esc(w.words)}</span></button>`;
    if (w.elements.length > 1) {
      html += '<div class="stack-warning-at">';
      for (const id of w.elements) html += `<button class="btn sm" data-act="stackwarning" data-a="${esc(id)}">${esc(id)}</button>`;
      html += '</div>';
    }
    html += '</div>';
  }
  return html;
}

ACT.stackwarning = (button) => select(button.dataset.a);

/** The count in the status bar, and the ribbon's Warnings, show the list. */
ACT.warnlist = () => {
  BOPEN.add('Warnings');
  drawBrowser();
  $('#browser [data-k="Warnings"]')?.scrollIntoView({ block: 'start' });
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.models({ id: 'warnings', order: 50, open: () => loadWarnings(), forget: forgetWarnings });
register.logs({ id: 'warnings', order: 20, entry: (entry) => warningsChanged(entry) });

// What files loaded before this one use from it, bound once it has loaded.
provide({
  get warningsCount() { return warningsCount; }, get warningsList() { return warningsList; },
});
