// The registry: what the tools, the disciplines and the packs plug into the core with (note
// A96-tool-architecture.md). It has the Transport page's shape (demo/transport/js/registry.js):
// one list per kind, a definition checked when it is registered, entries in `order` and then in the
// order they were registered, and country or content packs that register between beginPack and
// endPack. It is an ES module, and it never touches the page: a tool registers when its file loads,
// the core reads the lists when it draws, picks, shows a palette or builds the ribbon.
//
// The core asks a kind's entries in order and, for a question one entry answers, takes the first
// answer that is not `undefined`; an entry that has nothing to say returns `undefined`. Each kind
// below says where the core asks it. A tool's own clicks and changes keep the demo's tables (ACT and
// CHG, by name), which the ribbon and the palettes already call through.

// Field types, as Transport's: s text, n number, f function, b true or false, a list.
const KINDS = {
  // A discipline: its ribbon and its tools (the shared ribbon's rule, one ribbon per discipline).
  disciplines: { req: { id: 's', label: 's' }, opt: { order: 'n' } },
  // A tool: what it is for the plan's `S.tool`, its discipline, the commands it sends up the log,
  // the label of its section of the two-browser test, and what takes its clicks in the plan while it
  // is the tool: `place(at, event)`, after a press has reached the plan's own handler, or `press(event)`,
  // before anything else hears the press (core/plan.js), for a tool whose presses would otherwise pick
  // what is under them (a grid's ends, a sketch's corners, a dimension's references). A tool with
  // neither takes no click; the ribbon's check (core/ribbon-check.js) names its button.
  tools: { req: { id: 's', discipline: 's' }, opt: { order: 'n', place: 'f', press: 'f', commands: 'a', test: 's' } },
  // The live ribbon (core/ribbon.js): each adds its buttons to the ribbon's config. Under 1000, after
  // the core's places and its first entries (the views, Link, Load family, Share, the open view's
  // graphics, Warnings, the Modify tab's Modify and Properties, Undo and Redo, the File menu, or
  // Workshop's own tabs on its view) and before its last (Manage's Exchange and Types
  // panels, the quick access bar's Default 3D and Close other views, a selected wall's, door's or
  // window's Modify tab); 1000 and over, after those (a contextual tab of its own selection).
  ribbons: { req: { id: 's', ribbon: 'f' }, opt: { order: 'n' } },
  // The line under the ribbon while a tool is in use: the first answer.
  hints: { req: { id: 's', hint: 'f' }, opt: { order: 'n' } },
  // The side panel: a tool's part, for the selected element or for itself while in use. The first
  // answer is shown; one marked `always` is asked even after an earlier answer, as the page always has.
  palettes: { req: { id: 's', palette: 'f' }, opt: { order: 'n', always: 'b' } },
  // Rows a tool adds under the core's own rows for a selected element of its kind (every answer).
  properties: { req: { id: 's', properties: 'f' }, opt: { order: 'n' } },
  // A type's own Type Properties box ("Edit Type" under the selected element's type): the first
  // whose `edits(view)` answers for the element's parameters view opens with `open(typeId)`.
  typeEditors: { req: { id: 's', edits: 'f', open: 'f' }, opt: { order: 'n' } },
  // The side panel for a selection that is not an element (a dimension, a grid): the first answer.
  selections: { req: { id: 's', selection: 'f' }, opt: { order: 'n' } },
  // A kind of element: which elements are its own (`owns`), how the plan draws one (`inPlan`, and
  // `unbuilt` to draw it before it has a shape), and how it is picked and dragged (`pickOnly`: picked,
  // never claimed by a drag; `drags(el, hosted)`: false keeps it still; `move`: the command a hosted one
  // is moved along its host with; `everyPlan`: the kind of record it is when it stands on no level, as
  // a site's tile does, at its points' elevations from the project's zero: every floor plan holds it,
  // and the page lists it by that kind with each level's elements; `near(id, box)`: false when the
  // piece `id` of any kind cannot be in the view's box `[x0, y0, x1, y1]` (millimetres), so the page
  // neither loads it with the listing nor for an entry until it holds it, as a site's tile out of
  // view; `undefined` when it has nothing to say).
  // What the plan draws of a built shape at the open plan's cut plane where that is not its outline
  // as built (a slanted wall, job 28.32): `cut(piece)` gives { parts, outline, beyond } (`parts` and
  // `outline` as a display's, `beyond` the SVG of what lies below the cut plane outside the cut, in
  // projection lines), or undefined to draw the shape as built.
  planCuts: { req: { id: 's', cut: 'f' }, opt: { order: 'n' } },
  elements: {
    req: { id: 's', owns: 'f' },
    opt: { order: 'n', inPlan: 'f', unbuilt: 'b', pickOnly: 'b', drags: 'f', move: 's', everyPlan: 's', near: 'f' },
  },
  // A kind of element's boundary handles (plan job 25.5, tools/modify/boundary-grips.js): the first
  // answer of `outline(el)` for the selected element, `{ loops }` (its loops as they stand, the outer
  // first, each a list of corners `{ id, at: [x, y] }` in the model's grid steps, `id` the edge from
  // that corner where the kind names its edges) or `{ why }` when it has none; `send(el, loops)` the
  // command and its arguments, `[cmd, args]`, that give it `loops`.
  grips: { req: { id: 's', outline: 'f', send: 'f' }, opt: { order: 'n' } },
  // A tool's own picks in the plan on a selected element (a floor's slope arrow or edges, a slab's
  // shape points): `busy(el)` is true while the tool waits for a click on `el`, and the selection's
  // handles stand aside so the click reaches the tool (tools/modify/boundary-grips.js).
  picking: { req: { id: 's', busy: 'f' }, opt: { order: 'n' } },
  // Rows of a selected element's handles (what they do, the server's refusal of a drag):
  // `rows(piece)`, every answer, under whichever palette shows the element, its kind's own included.
  handleRows: { req: { id: 's', rows: 'f' }, opt: { order: 'n' } },
  // A kind of mark the plan draws that can be chosen with others (core/selection.js): the selector
  // of one mark (`pick`, such as `g.datum.own`), the data attribute holding its ID (`key`, such as
  // `datum` for `data-datum`), its kind in words when the mark does not say (`kind`), and the records
  // behind the marks when the tool holds them (`records()`, a Map of ID to `{ el }` as `C.elements`
  // holds an element: for a mark's kind and type, and Select all instances in the model).
  picks: { req: { id: 's', pick: 's', key: 's' }, opt: { order: 'n', kind: 's', records: 'f' } },
  // What Tab offers after an element under the pointer (core/selection.js): the chain it is joined in,
  // itself among them (walls end to end), as a list of IDs; the first answer.
  chains: { req: { id: 's', chain: 'f' }, opt: { order: 'n' } },
  // How the plan stacks the elements: the first answer for an element, else walls over the rest.
  drawOrders: { req: { id: 's', drawOrder: 'f' }, opt: { order: 'n' } },
  // The plan's layers: `before` runs before anything is drawn; `under(scale)` is drawn under the
  // elements, `over(scale)` over them, and `note()` above the drawing. `replaces()` true: the pane shows
  // something in place of the plan (a section opened in it), so the live elements are not drawn.
  layers: { req: { id: 's' }, opt: { order: 'n', before: 'f', under: 'f', over: 'f', note: 'f', replaces: 'f' } },
  // The open model: `forget()` when it closes, `open(model)` (awaited, in order) when it opens.
  models: { req: { id: 's' }, opt: { order: 'n', open: 'f', forget: 'f' } },
  // An entry of the log for the open model, after the elements have taken it.
  logs: { req: { id: 's', entry: 'f' }, opt: { order: 'n' } },
  // A checkpoint of the open model: the server's note of what it built again (`entry.args`: `through`,
  // the log number it covers, and `bodies`, each element it built and the body it built). Told as it
  // arrives, before this page compares it with its own shapes, so a keeper of what the server built
  // (the 3D view's whole model, core/view3d/feeders/model.js) can fetch what changed.
  checkpoints: { req: { id: 's', checkpoint: 'f' }, opt: { order: 'n' } },
  // What puts elements into the 3D view's store (core/view3d/store.js): `feed(store)` is asked, in order,
  // each frame the 3D view is shown and something changed (never while it is hidden), and hands the
  // store the elements it owns; `forget(store)` when the model closes, to drop them; `stats()` gives
  // plain figures for `window.spare.three.stats()` (what it asked for, held, failed), or null; `pause()` when the
  // 3D view is left (stop what is being fetched) and `resume()` when it is shown again; `notice()` words for
  // the view when something could not be loaded, or null.
  feeders3d: { req: { id: 's', feed: 'f' }, opt: { order: 'n', forget: 'f', stats: 'f', pause: 'f', resume: 'f', notice: 'f' } },
  // What the 3D view does before it draws a frame (core/view3d/steps/): `step(frame)` is asked, in order,
  // for every frame drawn, after the feeders have fed the store and the camera's near and far planes are
  // set, with `frame.camera` and `frame.store` (core/view3d/store.js).
  steps3d: { req: { id: 's', step: 'f' }, opt: { order: 'n' } },
  // A 2D view (core/nav2d.js): the wheel zooms it about the point under the cursor, a middle-button
  // drag pans it (with Ctrl, zooms it), a double middle click zooms it to fit, a pinch zooms it, the
  // zoom shortcuts work in it, and each view tab keeps its own zoom and place and its own way back.
  // `shows()` true while it is the view on screen; `host()` the element that holds its drawing and is
  // never replaced (the wheel and the mouse buttons are heard there); `svg()` its drawing now; `fit()`
  // the box [x, y, w, h] zoom to fit shows; `box()` the viewBox it draws from S.zoom and S.zc over that box.
  views2d: { req: { id: 's', shows: 'f', host: 'f', svg: 'f', fit: 'f', box: 'f' }, opt: { order: 'n' } },
  // A command with a keyboard shortcut (core/shortcuts.js): `label` its name, `keys` its letters (one to
  // three each, typed with no Enter; a command may have several), `run()` what it does, and `when()`
  // true while it can run (none: always). The first entry with the letters typed runs.
  shortcuts: { req: { id: 's', label: 's', keys: 'a', run: 'f' }, opt: { order: 'n', when: 'f' } },
  // Entries of the right-click menu in a view (core/menu.js): `items(event)` gives this entry's rows
  // for the right-click `event` (what is under the pointer is `event.target`), each `{ label, run }`
  // with `key` its underlined letter and `disabled` true to show it greyed, or undefined for none.
  // Each entry's rows are a group of the menu, a line between groups, in `order`.
  menus: { req: { id: 's', items: 'f' }, opt: { order: 'n' } },
  // A dialog of the Manage tab, by the name it is opened with.
  // `title` is the dialog's heading and `load(base, get)` (awaited) reads its data from the model's URL `base`
  // with `get` (the page's api call) into `m.data`: a tool that has both needs nothing in core/dialogs.js.
  dialogs: { req: { id: 's', html: 'f' }, opt: { order: 'n', title: 's', load: 'f' } },
  // How a tool reads its panel's data again (`reread`, a promise once drawn), for the commands its
  // panel sends (by the `where` they are sent with): a control the person changed keeps their value
  // until the server answers and the tool has read its data again (core/problems.js, held values).
  holds: { req: { id: 's', where: 'a', reread: 'f' }, opt: { order: 'n' } },
  // A failure the person was just shown: an edit of this page's the server turned back, a request
  // it answered with "Something went wrong", a body built here that differs from the server's.
  // Every entry is told, in order: `failure({ code, words, element, request, edit })` (piece A100).
  failures: { req: { id: 's', failure: 'f' }, opt: { order: 'n' } },
  // A part of Your account, under who is signed in (core/frame.js): `html()` is asked each time it
  // opens, in order, and gives the part's markup, or '' when it has nothing for this person.
  accountParts: { req: { id: 's', html: 'f' }, opt: { order: 'n' } },
};

const TYPE_OK = {
  s: (v) => typeof v === 'string' && v.length > 0,
  n: (v) => typeof v === 'number' && Number.isFinite(v),
  f: (v) => typeof v === 'function',
  b: (v) => typeof v === 'boolean',
  a: (v) => Array.isArray(v),
};
const TYPE_NAME = { s: 'a non-empty string', n: 'a number', f: 'a function', b: 'true or false', a: 'a list' };

const lists = {};
for (const kind of Object.keys(KINDS)) lists[kind] = [];
const sorted = new Map(); // kind and pack -> the kind's entries in order, until one is added
let seq = 0;

function check(kind, def) {
  const K = KINDS[kind];
  if (!def || typeof def !== 'object') throw new TypeError(`register.${kind}: pass an object, got ${def}`);
  const who = `register.${kind}(${JSON.stringify(def.id ?? '?')})`;
  for (const [field, type] of Object.entries(K.req)) {
    if (!TYPE_OK[type](def[field])) throw new TypeError(`${who}: '${field}' must be ${TYPE_NAME[type]}`);
  }
  for (const [field, type] of Object.entries(K.opt)) {
    if (def[field] !== undefined && !TYPE_OK[type](def[field])) throw new TypeError(`${who}: '${field}' must be ${TYPE_NAME[type]}`);
  }
  for (const field of Object.keys(def)) {
    if (!(field in K.req) && !(field in K.opt) && field !== 'pack') throw new TypeError(`${who}: no field '${field}' in this kind`);
  }
  if (!/^[a-z][\w-]*$/i.test(def.id)) throw new TypeError(`${who}: 'id' may only hold letters, digits, '-' and '_'`);
}

/* Country and content packs (app/packs/README.md), as Transport's: a pack's files load between
   beginPack and endPack, and everything they register carries the pack's id and takes part only on a
   project of that pack. A pack's entry of the same id as a core one replaces it on that pack's
   projects; the core one stays everywhere else. */
const packs = [];
let loading = null;
let packOf = () => null;

function beginPack(def) {
  if (!def || !/^[a-z][a-z0-9-]*$/.test(def.id || '') || typeof def.name !== 'string' || !def.name) {
    throw new TypeError('beginPack: give an id (a lower-case code such as nz) and a name');
  }
  if (loading) throw new TypeError(`beginPack(${def.id}): pack '${loading}' is still loading; end it with endPack() first`);
  const i = packs.findIndex((p) => p.id === def.id);
  if (i >= 0) packs[i] = { ...def };
  else packs.push({ ...def });
  loading = def.id;
  sorted.clear();
  return def;
}

function endPack() {
  loading = null;
}

/** How the core says which pack the open project is of: a function giving a pack's id, or null. */
function usePack(fn) {
  packOf = fn;
  sorted.clear();
}

/** The open project's pack: the one it names when installed, else the first installed, else none. */
function country() {
  const id = packOf();
  return packs.find((p) => p.id === id) || packs[0] || null;
}

function add(kind, def) {
  check(kind, def);
  const pack = def.pack || loading || '';
  const L = lists[kind];
  const i = L.findIndex((d) => d.id === def.id && (d.pack || '') === pack);
  const entry = { order: 1000, ...def, seq: i >= 0 ? L[i].seq : seq++ };
  if (pack) entry.pack = pack;
  if (i >= 0) L[i] = entry;
  else L.push(entry);
  sorted.clear();
  return entry;
}

/** A kind's entries for the open project, in order: the core's, with its pack's in place of those it replaces. */
function entries(kind) {
  if (!lists[kind]) throw new TypeError(`entries: no kind '${kind}'. Kinds: ${Object.keys(KINDS).join(', ')}`);
  const on = country()?.id || '';
  const key = `${kind}/${on}`;
  let out = sorted.get(key);
  if (!out) {
    const mine = new Set(lists[kind].filter((d) => d.pack && d.pack === on).map((d) => d.id));
    out = lists[kind].filter((d) => (d.pack ? d.pack === on : !mine.has(d.id))).sort((a, b) => a.order - b.order || a.seq - b.seq);
    sorted.set(key, out);
  }
  return out;
}

/** A kind's entry of this id for the open project, or null. */
const registered = (kind, id) => entries(kind).find((d) => d.id === id) || null;

/** The first answer of a kind's entries that is not undefined, asking each in order (`ask(entry)`). */
function firstAnswer(kind, ask) {
  for (const entry of entries(kind)) {
    const answer = ask(entry);
    if (answer !== undefined) return answer;
  }
  return undefined;
}

const register = {};
for (const kind of Object.keys(KINDS)) register[kind] = (def) => add(kind, def);

export { KINDS, beginPack, country, endPack, entries, firstAnswer, register, registered, usePack };
