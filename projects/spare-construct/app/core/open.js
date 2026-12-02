// Opening a model or a package.

import { late } from './late.js';
import { entries } from './registry.js';
import { C, api, fileUrl, levelIdOf, levelOf, say } from './state.js';
import { builderFor, fromStored, loadClaims, loadLinks, loadPieces } from './shapes.js';
import { send } from './channel.js';

// --- Opening a model or a package ---

ACT.stackmodel = async (button) => {
  const team = C.data.teams.find((t) => t.id === button.dataset.team);
  const folder = team.folders.find((f) => f.kind === 'wip');
  await openModel(team.id, folder.models.find((m) => m.id === button.dataset.a));
  showPlan();
};

ACT.stackpackage = async (button) => {
  const { a: id, team, folder } = button.dataset;
  await openPackage(team, folder, id);
  showPlan();
};

function showPlan() {
  if (S.screen !== 'plan' && S.screen !== '3d') go(`plan:${S.view}`);
  else refresh();
}

function forgetTheOpenModel() {
  if (C.model) {
    send({ t: 'stop', document: C.model.id });
    C.watching.delete(C.model.id);
  }
  for (const id of C.linked.keys()) {
    send({ t: 'stop', document: id });
    C.watching.delete(id);
  }
  C.linked.clear();
  C.fixed.clear();
  C.elements.clear();
  C.claims.clear();
  C.links = [];
  C.steps = { undo: null, redo: null };
  C.params = C.typeList = C.manage = C.wallTypes = null;
  // What was being asked for is the old model's: its answer is not wanted (core/parameters.js). And the keys of the lists let go above
  // are let go with them: a key kept for a list that is no longer held was never asked for again when the model was opened afresh,
  // and the wall tool's palette waited for its types for good (tools/architecture/wall.js, core/parameters.js).
  C.paramsLoading = C.wallTypesLoading = C.typeListLoading = null;
  C.views = C.openView = C.drawn = C.templates = null;
  C.schedules = C.sched = C.scheduleCategories = null;
  clearTimeout(C.schedulesTimer);
  C.problems.clear();
  C.asked.clear();
  C.holds.clear();
  C.cuts = false;
  C.version = null; // a version opened read-only is left with the model it was of (tools/project/versions.js)
  C.builder = null;
  for (const entry of entries('models')) if (entry.forget) entry.forget(); // what each tool keeps of the model (register.models)
  S.sel = null;
  late.WS.elements.clear();
  late.WS.loaded = false;
  late.workshopChanged({});
}

let opening = 0; // which opening is the latest: an earlier one still loading stops where it is

async function openModel(team, model) {
  const mine = (opening += 1);
  const builder = await builderFor(model);
  if (mine !== opening) return;
  forgetTheOpenModel();
  C.model = model;
  C.team = team;
  C.viewing = !builder;
  C.builder = builder;
  C.cuts = Boolean(builder) && typeof builder.shapes.build_hosting === 'function';
  C.readOnly = C.viewing;
  C.watching.add(model.id);
  send({ t: 'watch', document: model.id, since: C.head });
  // A person who opens another model while this one is still loading leaves it behind: what it
  // went on to load and run (its tools' opening, reading whichever model is open by then) would be
  // done for the model that is open now, a second time.
  await loadPieces();
  if (mine !== opening) return;
  const still = () => mine === opening;
  await loadClaims(still);
  if (!still()) return;
  await loadLinks(still);
  if (!still()) return;
  for (const entry of entries('models')) {
    if (!entry.open) continue;
    await entry.open(model); // in order, each awaited (register.models)
    if (mine !== opening) return;
  }
}

async function openPackage(team, folder, id) {
  opening += 1;
  forgetTheOpenModel();
  C.model = null;
  C.readOnly = true;
  C.viewing = false;
  const file = await api(fileUrl(team, folder, id));
  showFixed(file);
  say(`A fixed version: ${file.elements.length} elements.`);
}

/** Closes the open model and shows a file already in hand read-only, as openPackage does with a package's: a version of the model
 *  (job 19.1, tools/project/versions.js), which the caller has already asked the server for. */
function openFixed(file) {
  forgetTheOpenModel();
  C.model = null;
  C.readOnly = true;
  C.viewing = false;
  showFixed(file);
}

/** What shows a fixed file: its elements on the plan's level, and Workshop's parts. */
function showFixed(file) {
  showPackage(file);
  C.file = file;
  for (const piece of file.elements) {
    if (late.isWorkshop(piece.element)) late.WS.elements.set(piece.element.id, { el: piece.element, hash: null, seq: 0 });
  }
  late.WS.loaded = true;
  late.workshopChanged({});
}

/** A package carries finished shapes, so it is drawn as it came and never rebuilt. */
const packaged = (piece) => ({ el: piece.element, ...fromStored(piece), seq: 0 });

function showPackage(file) {
  for (const piece of file.elements) {
    if (levelIdOf(piece.element) === levelOf()) C.elements.set(piece.element.id, packaged(piece));
  }
}

export { openFixed, openModel, packaged, showPackage, showPlan };
