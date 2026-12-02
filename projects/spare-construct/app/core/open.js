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
  // And their reads' marks (core/state.js, readInBackground): a mark kept with its answer gone would
  // stop the same read being asked again, and the model opened again would never show them.
  C.paramsLoading = C.typeListLoading = C.wallTypesLoading = null;
  C.views = C.openView = C.drawn = C.templates = null;
  C.schedules = C.sched = C.scheduleCategories = null;
  clearTimeout(C.schedulesTimer);
  C.problems.clear();
  C.asked.clear();
  C.holds.clear();
  C.cuts = false;
  C.builder = null;
  for (const entry of entries('models')) if (entry.forget) entry.forget(); // what each tool keeps of the model (register.models)
  S.sel = null;
  late.WS.elements.clear();
  late.WS.loaded = false;
  late.workshopChanged({});
}

let opening = 0; // which opening is the latest: an earlier one still loading stops where it is

/** The project is closed: an opening of one of its models still loading stops where it is. */
function stopOpening() {
  opening += 1;
}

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
  const mine = (opening += 1);
  forgetTheOpenModel();
  C.model = null;
  C.readOnly = true;
  C.viewing = false;
  const file = await api(fileUrl(team, folder, id));
  if (mine !== opening) return; // a model or another package was opened while this one came: nothing of it is kept
  showPackage(file);
  C.file = file;
  for (const piece of file.elements) {
    if (late.isWorkshop(piece.element)) late.WS.elements.set(piece.element.id, { el: piece.element, hash: null, seq: 0 });
  }
  late.WS.loaded = true;
  late.workshopChanged({});
  say(`A fixed version: ${file.elements.length} elements.`);
}

/** A package carries finished shapes, so it is drawn as it came and never rebuilt. */
const packaged = (piece) => ({ el: piece.element, ...fromStored(piece), seq: 0 });

function showPackage(file) {
  for (const piece of file.elements) {
    if (levelIdOf(piece.element) === levelOf()) C.elements.set(piece.element.id, packaged(piece));
  }
}

export { openModel, packaged, showPackage, stopOpening };
