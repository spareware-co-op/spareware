// The core's state: the connection's shared state (C), constants and small helpers, and the calls to the server's API.

import { entries } from './registry.js';

const SNAP_MM = 50;
const SEND_EVERY_MS = 40;
const NOT_YET = 'That isn’t connected to the server yet.';
// The demo's commands that still mean something here. Anything else would change sample data.
const WORKS = new Set([
  'go', 'view', 'vtab', 'vclose', 'vcloseothers', 'browser', 'uipal', 'dockreset', 'pref', 'zoom',
  'tool', 'dtool', 'seltool', 'deselect', 'closeAll', 'dgclose', 'discmenu', 'account', 'vbmenu',
  'detailset', 'disc', 'warnlist',
]);

const C = {
  me: null,
  hub: null,
  people: null,
  projects: [],
  project: null,
  data: null, // the project as the server listed it
  model: null, // the open model's row
  team: null,
  readOnly: false,
  level: 0, // the level the pieces in hand are from
  elements: new Map(), // id -> { el, shape, failed, hash, seq }
  claims: new Map(),
  links: [],
  linked: new Map(), // live-linked model id -> Map of elements, as above
  fixed: new Map(), // link id -> elements of a package
  models: new Map(), // id -> a model's row, for the models this person can see
  client: crypto.randomUUID(),
  counter: 0,
  head: 0,
  pending: [],
  socket: null,
  connected: false,
  watching: new Set(),
  arriving: [], // other people's edits, until they are drawn
  latencies: [], // how long those took, from leaving their browser to drawn in this one
  journeys: [], // the same, split: to the server, on to this page, then onto the screen
  log: [],
  three: null,
  builders: new Map(), // package -> its shape builder once loaded, or null if this browser can't
  builder: null, // the open model's shape builder, for the seats the page asks of it
  viewing: false, // this browser can't build the open model, so it draws what's stored
  cuts: false, // the open model's package cuts what is hosted in a wall, as the server builds it
  checked: 0, // bodies compared with the server's
  mismatches: [], // and any that differed
  applying: new Map(), // document -> the entries (by seq) this page is still applying: loads, hosts built again
  waitingCheckpoints: [], // checkpoints that wait for those entries, in the order they came
  steps: { undo: null, redo: null }, // what this person can undo and redo in the open model
  views: null, // the open model's views as the server lists them, by name; null until they come
  openView: null, // the ID of the model's view whose plan the server draws in the plan pane
  drawn: null, // the server's drawing of that view: { view, svg, skipped } or { view, error }
};
window.spare = C; // the browser test reads this

// What this page was doing, kept so a slow edit says where its time went. Diagnostics only: they
// read the clock and change nothing the page does.
C.longTasks = []; // stretches the main thread was held for 50 ms or more: { at, ms }
C.doing = []; // named stretches of this page's own work, 2 ms or more: { what, at, ms }
C.asking = []; // what it asked the server for: { path, at, ms }
C.frames = []; // frames that took 50 ms or more to be drawn: { at, ms, render, layout }
try {
  new PerformanceObserver((list) => {
    for (const task of list.getEntries()) {
      C.longTasks.push({ at: Math.round(performance.timeOrigin + task.startTime), ms: Math.round(task.duration) });
    }
  }).observe({ type: 'longtask', buffered: true });
} catch {
  // A browser without long-task reports just has none.
}
try {
  new PerformanceObserver((list) => {
    for (const frame of list.getEntries()) {
      C.frames.push({
        at: Math.round(performance.timeOrigin + frame.startTime),
        ms: Math.round(frame.duration),
        render: Math.round(frame.renderStart - frame.startTime), // from the frame's start to its drawing step
        layout: Math.round(frame.styleAndLayoutStart - frame.startTime),
      });
    }
  }).observe({ type: 'long-animation-frame', buffered: true });
} catch {
  // A browser without long-frame reports just has none.
}
/** Runs `work` and notes how long it held the page, if it did for 2 ms or more. */
function spent(what, work) {
  const at = Date.now();
  try {
    return work();
  } finally {
    const ms = Date.now() - at;
    if (ms >= 2) C.doing.push({ what, at, ms });
  }
}
/** What the page was doing, and waiting on the server for, between two clock readings. */
C.busyIn = (from, to) => ({
  longTasks: C.longTasks.filter((t) => t.at + t.ms >= from && t.at <= to),
  doing: C.doing.filter((d) => d.at + d.ms >= from && d.at <= to),
  frames: C.frames.filter((f) => f.at + f.ms >= from && f.at <= to),
  asking: C.asking.filter((a) => a.at + a.ms >= from && a.at <= to),
});

const named = (person) => person[0].toUpperCase() + person.slice(1);
// The level the plan shows and a new element is tied to: one chosen in Levels, or the floor plan's own.
const levelOf = () => C.planLevel?.id ?? (S.view === 'l2' ? '2' : '1');
const planName = () =>
  C.views?.find((view) => view.id === C.openView)?.name ?? (C.planLevel ? `${C.planLevel.name} plan` : VIEWS[S.view]?.name);
/** The ID of the level a record stands on: its tie, or the level its old integer names (construct-levels' FORMAT.md). */
const levelIdOf = (record) =>
  record.props?.['@level'] ?? (record.level > 0 ? String(record.level) : record.level < 0 ? `m${-record.level}` : null);
/** Whether the open plan holds a record: one on its level, or one of a kind every plan holds (register.elements, `everyPlan`). */
const inThisPlan = (record) =>
  levelIdOf(record) === levelOf() || entries('elements').some((kind) => kind.everyPlan && kind.owns(record));
const say = (text) => toast(esc(text));
const initials = (name) => name.slice(0, 2).toUpperCase();

async function api(path, options) {
  const asked = Date.now();
  const response = await fetch(path, options);
  const body = await response.json().catch(() => ({}));
  // The server's ID of the request, which its own lines for it carry (a report asks for them).
  const request = response.headers.get('x-request-id') || undefined;
  C.asking.push({ path: String(path).split('/').slice(-2).join('/'), at: asked, ms: Date.now() - asked, request, status: response.status });
  if (!response.ok) {
    const error = new Error(body.error || response.statusText);
    error.status = response.status;
    error.request = request;
    // "Something went wrong": every failures entry is told (register.failures).
    if (response.status >= 500) for (const hook of entries('failures')) hook.failure({ code: 'server.failed', words: error.message, request });
    throw error;
  }
  return body;
}

const post = (path, body) =>
  api(path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });

const modelUrl = (model) => `/api/projects/${C.project}/models/${model}`;
const fileUrl = (team, folder, id) =>
  `/api/projects/${C.project}/teams/${team}/folders/${folder}/packages/${id}/file`;

// Which opening of a model or a package is the latest (core/open.js moves it on at each, and when a
// project is closed): an opening still loading when a later one began stops where it is.
C.opening = 0;

/**
 * What is open: the project, the model and which opening of it. What the page reads of the open model
 * is kept under a key that begins with this, and an answer is kept only while it is still what is
 * open: one that comes after the model was left is dropped, even if the same model was opened again
 * since (its key is the earlier opening's).
 */
const openKey = () => `${C.project}/${C.model?.id ?? ''}/${C.opening}`;
/** Whether `key` (a kept read's, or a mark) is of what is open now. */
const ofOpen = (key) => typeof key === 'string' && key.startsWith(`${openKey()}/`);

/**
 * A read of the open model that the page keeps in the background (a tool's types, the model's levels,
 * the selected element's parameters). `key` begins with `openKey()`, and `C[mark] = key` says the read
 * is on its way, so a second read of the same key does not start; `path` is read under the model's
 * URL. `keep` is given the answer only if the mark still names this read (a later read in its place,
 * for another element say, is the one kept) and what was open when it was asked still is. A read that
 * fails frees its mark, so the next use asks again.
 */
function readInBackground(path, mark, key, keep) {
  const open = openKey();
  C[mark] = key;
  api(`${modelUrl(C.model.id)}/${path}`).then(
    (answer) => {
      if (C[mark] === key && openKey() === open) keep(answer);
    },
    () => {
      if (C[mark] === key) C[mark] = null;
    },
  );
}

export {
  C, NOT_YET, SEND_EVERY_MS, SNAP_MM, WORKS, api, fileUrl, inThisPlan, initials, levelIdOf, levelOf, modelUrl,
  named, ofOpen, openKey, planName, post, readInBackground, say, spent,
};
