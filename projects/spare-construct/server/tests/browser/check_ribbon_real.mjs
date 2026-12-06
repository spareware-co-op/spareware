// The live ribbon's rule (app/core/ribbon-check.js, plan job 25.22, piece A154): every entry runs a
// command the page and its server carry out, and the check finds any that does not, and any greyed
// out in every state. Here the rules are tried on ribbons made up for the purpose, with the mock-up's
// own entries the owner found on the live page (a second Component button holding doors, a Grids
// switch that stayed pressed, a Window button with no window tool) and the real entries that stand
// beside them, and with stubs dressed as real ones (an action beside the mock-up's, a page command or
// a tool that does nothing). The ribbon the page shows is asked in the two-browser test's section
// "The ribbon holds only real commands". No browser needed.
//
//   node check_ribbon_real.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const core = (file) => import(pathToFileURL(resolve(here, '../../../app/core', file)).href);
const { alwaysDisabled, pageRuns, shownEntries, stub, unbacked } = await core('ribbon-check.js');
const { WORKS } = await core('works.js');

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};

// Stand-ins for what the page's own functions call; never run here.
const edit = () => {};
const openManage = () => {};
const say = () => {};
const NOT_YET = '';
const opened = [];

// What the page has, as the frame sets it after a model is open: its own commands and the tools
// registered, each with its function (a real one does something; two are stubs dressed as real).
const runs = pageRuns({
  commands: {
    stackundo: () => edit('edit.undo', {}),
    stackredo: () => edit('edit.redo', {}),
    stacklink: () => openManage('link'),
    stackfamilies: () => openManage('families'),
    stackviewgraphics: () => {
      openManage('graphics');
    },
    stackdelete: () => edit('element.delete', {}),
    stackcoming: () => {},
    stackwaits: () => say(NOT_YET),
  },
  tools: {
    'architecture:wall': (at, event) => edit('wall.draw', { at, shift: event.shiftKey }),
    'architecture:door': (at) => edit('hosted.place', { at }),
    'architecture:component': (at) => edit('family.place', { at }),
    'architecture:dim': (event) => edit('dimension.create', { event }),
    'architecture:column': undefined,
    'architecture:curtain': () => {},
  },
  plans: ['l1', 'l2'],
  screens: ['plan', '3d'],
  open: ['l1', '3d'],
});
const dt = (tool) => ({ label: tool, act: 'dtool', a: `architecture:${tool}` });
const ribbon = (items, rest = {}) => ({ tabs: [{ id: 'arch', label: 'Architecture', panels: [{ label: 'Build', items }] }], ...rest });
const found = (items, rest) => unbacked(ribbon(items, rest), runs);

// --- What the page carries out passes ---
const real = ribbon(
  [
    dt('wall'),
    dt('door'),
    dt('component'),
    { stack: [{ label: 'Level 1 plan', act: 'view', a: 'l1' }, { label: 'Default 3D', act: 'go', a: '3d' }, { label: 'Link model', act: 'stacklink' }] },
    { label: 'Switch views', menu: [{ label: 'Level 1 plan', act: 'vtab', a: 'l1' }, { label: '3D view', act: 'vtab', a: '3d' }] },
    {
      label: 'User interface',
      menu: [{ label: 'Properties', act: 'uipal', a: 'props' }, { sep: 1 }, { label: 'Larger text', act: 'pref', a: 'large' }, { label: 'Put the palettes back', act: 'dockreset' }],
    },
    { label: 'Visibility', act: 'stackviewgraphics', disabled: true },
    { label: 'A page of its own', run: () => opened.push('part') },
  ],
  {
    contextual: [{ id: 'sel', label: 'Walls', panels: [{ label: 'Walls', items: [{ label: 'Delete', act: 'stackdelete' }, { label: 'Deselect', act: 'deselect' }] }] }],
    quick: [{ label: 'Undo', act: 'stackundo', disabled: true }, { label: 'Redo', act: 'stackredo' }, { sep: 1 }, { label: 'Dimension', act: 'dtool', a: 'architecture:dim' }],
    file: { label: 'File', items: [{ label: 'Load family', act: 'stackfamilies' }, { sep: 1 }, { label: 'Account', act: 'account' }] },
  },
);
check('a ribbon of the page’s own commands, tools, views and palettes runs everything', unbacked(real, runs).length === 0, unbacked(real, runs).join('; '));

// --- The mock-up's entries the owner found are each named ---
const component = {
  label: 'Component',
  act: 'go',
  a: 'family',
  split: true,
  menu: [{ label: 'Doors: Single swing', act: 'go', a: 'family' }, { label: 'Windows: Awning', act: 'famlib', a: 'win' }],
};
const left = found([dt('component'), component]);
check(
  'the second Component button, a split button to a screen the page does not have, is named with each entry of its menu',
  left.join('; ') ===
    'Architecture > Build > Component (go family); Architecture > Build > Component > Doors: Single swing (go family); Architecture > Build > Component > Windows: Awning (famlib win)',
  left.join('; '),
);
const grids = found([{ stack: [{ label: 'Room schedule', act: 'schedgo', a: 'rooms' }, { label: 'Grids', act: 'vcat', a: 'grids', pressed: true }] }]);
check(
  'a stack is looked into: the room schedule and the Grids switch (what a view shows is its own setting) are both named',
  grids.join('; ') === 'Architecture > Build > Room schedule (schedgo rooms); Architecture > Build > Grids (vcat grids)',
  grids.join('; '),
);
check('a tool button for a tool no file registers (Window) is named', found([dt('window')]).join() === 'Architecture > Build > window (dtool architecture:window)');
check('a tool button is matched on its discipline too', found([{ label: 'Wall', act: 'dtool', a: 'structure:wall' }]).length === 1);
check('a page command the page does not define is named', found([{ label: 'Import', act: 'stackimport' }]).join() === 'Architecture > Build > Import (stackimport)');
check('a placeholder with no action and no menu runs nothing, even greyed out', found([{ label: 'Waits', disabled: true }]).join() === 'Architecture > Build > Waits (runs nothing)');
check('a dropdown whose menu is empty runs nothing', found([{ label: 'Insert part', menu: [] }]).join() === 'Architecture > Build > Insert part (runs nothing)');
check('a dropdown with one sample entry is named for that entry', found([{ label: 'Plan views', menu: [{ label: 'Level 1 plan', act: 'view', a: 'l1' }, { label: 'Site plan', act: 'view', a: 'site' }] }]).join() === 'Architecture > Build > Plan views > Site plan (view site)');
check('a screen the page does not show is named (the start page, schedules, sheets)', found([{ label: 'Start', act: 'go', a: 'start' }, { label: 'Schedule', act: 'go', a: 'schedule' }]).length === 2);
check('a plan by name runs only for a plan the page draws', found([{ label: 'Level 1', act: 'go', a: 'plan:l1' }]).length === 0 && found([{ label: 'Site', act: 'go', a: 'plan:site' }]).length === 1);
check('a view tab runs only for a view that is open', found([{ label: 'Level 2 plan', act: 'vtab', a: 'l2' }]).length === 1);
check('a palette or a preference the frame does not keep is named', found([{ label: 'Levels', act: 'uipal', a: 'levels' }, { label: 'Dark', act: 'pref', a: 'dark' }]).length === 2);
check('the mock-up’s sample actions are named (save, tag all, align)', found([{ label: 'Save', act: 'save' }, { label: 'Tag all', act: 'tagall' }, { label: 'Align', act: 'modify', a: 'align' }]).length === 3);

// --- A stub dressed as a real entry is named ---
// The ribbon runs `act` before `run` (design/ribbon/ribbon.js), so a `run` beside the mock-up's action never runs.
const besides = found([{ label: 'Tag all', act: 'tagall', run: () => opened.push('tags') }]);
check('an entry with the mock-up’s action and a run of its own beside it is judged by its action, and named', besides.join() === 'Architecture > Build > Tag all (tagall)', besides.join());
check('a run that does nothing is named', found([{ label: 'Coming', run: () => {} }]).join() === 'Architecture > Build > Coming (runs nothing)');
check('a run that only says it is not connected is named', found([{ label: 'Waits', run: () => say(NOT_YET) }]).join() === 'Architecture > Build > Waits (runs nothing)');
const stubs = found([{ label: 'Coming', act: 'stackcoming' }, { label: 'Waits', act: 'stackwaits' }]);
check('a page command that is a stub (an empty body, or only the not-connected words) is named', stubs.join('; ') === 'Architecture > Build > Coming (stackcoming); Architecture > Build > Waits (stackwaits)', stubs.join('; '));
const handless = found([dt('column'), dt('curtain'), { label: 'Column', act: 'tool', a: 'column' }]);
check(
  'a tool registered with nothing that takes its clicks, or with a stub, is named, from its tab and by its id',
  handless.join('; ') === 'Architecture > Build > column (dtool architecture:column); Architecture > Build > curtain (dtool architecture:curtain); Architecture > Build > Column (tool column)',
  handless.join('; '),
);
check('a tool with a handler is real by its id too', found([{ label: 'Wall', act: 'tool', a: 'wall' }]).length === 0);

// --- The frame's commands are the frame's own list (app/core/works.js), not a copy ---
const kept = [...WORKS].filter((act) => !['view', 'vtab', 'go', 'dtool', 'tool', 'uipal', 'pref'].includes(act));
check('every command the frame keeps that takes no argument the page may lack runs', found(kept.map((act) => ({ label: act, act }))).length === 0, found(kept.map((act) => ({ label: act, act }))).join('; '));
check('a demo command the frame does not keep is named', !WORKS.has('famlib') && found([{ label: 'Library', act: 'famlib' }]).length === 1);

// --- Every part of the ribbon is looked at: contextual tabs, the quick access bar, the File menu and its side ---
const everywhere = unbacked(
  {
    tabs: [],
    contextual: [{ id: 'v-3d', label: '3D view', panels: [{ label: 'Look', items: [{ label: 'Turn', act: 'turn' }] }] }],
    quick: [{ label: 'Print set', act: 'on', a: 'sheet|print|' }],
    file: { label: 'File', items: [{ label: 'New project', act: 'on', a: 'start|startto|np' }], side: { head: 'Recent projects', items: [{ label: 'Old house', act: 'openrecent', a: '0' }] } },
  },
  runs,
);
check(
  'a contextual tab, the quick access bar, the File menu and its side list are each looked at',
  everywhere.join('; ') === '3D view > Look > Turn (turn); Quick access > Print set (on sheet|print|); File > New project (on start|startto|np); File > Recent projects > Old house (openrecent 0)',
  everywhere.join('; '),
);
check('an empty ribbon, or none yet, runs nothing wrong', unbacked({}, runs).length === 0 && unbacked(undefined, runs).length === 0);

// --- An entry greyed out in every state the page was taken through is named ---
const state = (undo, view) =>
  shownEntries({
    tabs: [{ label: 'View', panels: [{ label: 'Graphics', items: [{ label: 'Visibility', act: 'stackviewgraphics', disabled: !view }, { label: 'Sweep', act: 'stackcoming', disabled: true }] }] }],
    quick: [{ label: 'Undo', act: 'stackundo', disabled: !undo }],
  });
check(
  'what the ribbon shows is each entry with whether it is greyed out',
  JSON.stringify(state(false, true)) ===
    JSON.stringify([
      { name: 'View > Graphics > Visibility', disabled: false },
      { name: 'View > Graphics > Sweep', disabled: true },
      { name: 'Quick access > Undo', disabled: true },
    ]),
  JSON.stringify(state(false, true)),
);
check('an entry greyed out in every state is named, and one greyed out only until a state gives it what it needs is not', alwaysDisabled([state(false, false), state(true, false), state(false, true)]).join() === 'View > Graphics > Sweep');
check('one state alone names every entry it greys out', alwaysDisabled([state(false, false)]).join('; ') === 'View > Graphics > Visibility; View > Graphics > Sweep; Quick access > Undo');
check(
  'an entry is judged only in the states that show it',
  alwaysDisabled([shownEntries(ribbon([{ label: 'Wall', act: 'dtool', a: 'architecture:wall' }])), shownEntries(ribbon([{ label: 'Delete', act: 'stackdelete', disabled: true }]))]).join() === 'Architecture > Build > Delete',
);

// --- What a stub is ---
for (const [fn, words] of [
  [() => {}, 'an empty arrow'],
  [async () => {}, 'an empty async arrow'],
  [function named() {}, 'an empty function'],
  [function named() {
    return;
  }, 'a function that only returns'],
  [() => undefined, 'an arrow giving nothing'],
  [({ a }) => {}, 'an empty arrow with a destructured parameter'],
  [() => say(NOT_YET), 'an arrow that only says it is not connected'],
  [() => {
    say(NOT_YET);
  }, 'a body that only says it is not connected'],
  [undefined, 'nothing at all'],
]) check(`${words} is a stub`, stub(fn));
for (const [fn, words] of [
  [() => edit('edit.undo', {}), 'an arrow that sends an edit'],
  [(button) => openManage(button.dataset.a), 'an arrow that opens a dialog'],
  [function named({ a }) {
    opened.push(a);
  }, 'a function with a destructured parameter that does something'],
  [() => say('Pick a wall first.'), 'an arrow that says something else'],
  [Math.max, 'a function of the language'],
]) check(`${words} is not a stub`, !stub(fn));

console.log(`check_ribbon_real: ${passed} checks passed`);
