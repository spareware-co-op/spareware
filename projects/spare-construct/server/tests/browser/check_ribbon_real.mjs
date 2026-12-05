// The live ribbon's rule (app/core/ribbon-check.js, plan job 25.22, piece A154): every entry runs a
// command the page and its server carry out, and the check finds any that does not. Here the rules
// are tried on ribbons made up for the purpose, with the mock-up's own entries the owner found on the
// live page (a second Component button holding doors, a Grids switch that stayed pressed, a Window
// button with no window tool) and the real entries that stand beside them. The ribbon the page shows
// is asked in the two-browser test's section "The ribbon holds only real commands". No browser needed.
//
//   node check_ribbon_real.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const { pageRuns, unbacked } = await import(pathToFileURL(resolve(here, '../../../app/core/ribbon-check.js')).href);

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};

// What the page has, as the frame sets it after a model is open.
const runs = pageRuns({
  commands: ['stackundo', 'stackredo', 'stacklink', 'stackfamilies', 'stackviewgraphics', 'stackdelete'],
  tools: ['architecture:wall', 'architecture:door', 'architecture:component', 'architecture:dim'],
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
    { label: 'A page of its own', run: () => {} },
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
  left.length === 3 &&
    left[0] === 'Architecture > Build > Component > Doors: Single swing (go family)' &&
    left[1] === 'Architecture > Build > Component > Windows: Awning (famlib win)' &&
    left[2] === 'Architecture > Build > Component (go family)',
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

console.log(`check_ribbon_real: ${passed} checks passed`);
