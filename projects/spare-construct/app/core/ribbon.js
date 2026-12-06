// The ribbon host (plan job 25.22, piece A154; note CON-A22-F1-P2-live-ribbon.md): the live page's
// ribbon, built only from what this page and its server carry out. The page was laid out on the
// demo's mock-up (demo/index.html), and its ribbon (`ribbonCfg` there) is the mock-up's: buttons
// that change only sample data, open screens this page does not have, or place what no tool places.
// None of it is read here. The tabs and panels below are the ribbon's places, in the order a person
// finds them; the core puts in its own commands (the views, links, sharing, the view's graphics, the
// Manage dialogs, the quick access bar, the File menu, a selection's Modify tab) and every tool adds
// its own buttons where they belong (register.ribbons: under 1000 before the core's last entries and
// its contextual tabs, 1000 and over after them). A panel or a tab that nothing filled is not shown.
// `window.spare.ribbonUnbacked()` lists any entry the page does not run (core/ribbon-check.js) and
// `window.spare.ribbonEntries()` every entry shown, greyed out or not; the two-browser test asks both
// in its section "The ribbon holds only real commands", so a mock-up entry, or one greyed out in every
// state, cannot come back unseen.
//
// The demo's globals it reads are the frame's own: S, DISC, VIEWS, OPEN, FLOORV, FRAMEV, DTOOLS,
// TOOLNAME, DT_, viewName, curView, WSF (Workshop's page), RB (the ribbon) and ACT.

import { late } from './late.js';
import { entries } from './registry.js';
import { C } from './state.js';
import { stepWords } from './undo.js';
import { pageRuns, shownEntries, unbacked } from './ribbon-check.js';
import { LIVE_SCREENS } from './works.js';
import { runningTool } from './options-bar.js';

// The ribbon's places: each tab, and the panels the core fills or a tool looks for by name. A tool
// that brings a panel of its own puts it where it belongs (the Datum panel after Build, the Text
// panel after Dimension).
const PLACES = [
  ['arch', 'Architecture', ['Build', 'Room and area', 'Views']],
  ['ins', 'Insert', ['Link', 'Load from library']],
  ['ann', 'Annotate', ['Dimension', 'Detail']],
  ['anl', 'Analyze', []],
  ['col', 'Collaborate', ['Share with other firms']],
  ['view', 'View', ['Graphics', 'Create', 'Windows']],
  ['man', 'Manage', ['Inquiry']],
  ['mod', 'Modify', ['Select', 'Properties', 'Modify', 'Measure']],
];

const tabOf = (config, id) => config.tabs.find((tab) => tab.id === id);
const panelOf = (config, tab, label) => tabOf(config, tab)?.panels.find((panel) => panel.label === label);
const fill = (config, tab, label, items) => panelOf(config, tab, label)?.items.push(...items);
const pref = (name) => document.documentElement.hasAttribute(`data-${name}`);

/** The Architecture discipline's places, with the core's own entries that come before the tools'. */
function architecture() {
  const places = new Set();
  const config = {
    tabs: PLACES.map(([id, label, panels]) => {
      const tab = { id, label, panels: panels.map((name) => ({ label: name, items: [] })) };
      places.add(tab);
      return tab;
    }),
    contextual: [],
    quick: undoRedo(),
    file: {
      label: 'File',
      items: [
        { label: 'Export IFC', icon: 'down', act: 'stackexportifc', tip: 'Download the open model as an IFC 4.3 file: its levels, walls and floors.', disabled: !C.model },
        { sep: 1 },
        { label: 'Account', icon: 'user', act: 'account' },
      ],
    },
  };
  const planButton = (view) => ({ act: 'view', a: view, label: VIEWS[view].name, icon: 'plan', pressed: S.screen === 'plan' && S.view === view });
  const threeD = { label: 'Default 3D', icon: 'cube', act: 'go', a: '3d', pressed: S.screen === '3d' };
  fill(config, 'arch', 'Views', [{ stack: [planButton('l1'), planButton('l2'), threeD] }]);
  fill(config, 'ins', 'Link', [
    { label: 'Link model', icon: 'link', act: 'stacklink', tip: 'Link a model: live from your team’s WIP, or from a Shared or Consumed folder.', disabled: !C.model },
  ]);
  fill(config, 'ins', 'Load from library', [
    { label: 'Load family', icon: 'family', act: 'stackfamilies', tip: 'The families of this model and of the library: load one into the model, reload one, or remove one that is not placed.', disabled: !C.model },
  ]);
  fill(config, 'col', 'Share with other firms', [
    { label: 'Share this model', icon: 'up', act: 'stackshare', a: C.model?.id, tip: 'Publish the open model as the next numbered package in your team’s Shared folder.', disabled: !C.model },
  ]);
  // What a view shows is set in that view's own settings, never by a switch on the ribbon.
  const view = Boolean(C.model && C.openView);
  const first = view ? '' : ' Open one of the model’s views in the project browser first.';
  fill(config, 'view', 'Graphics', [
    { label: 'Visibility', icon: 'eye', act: 'stackviewgraphics', tip: `What this view shows and how: each category shown or hidden, with its pens, patterns and colours.${first}`, disabled: !view },
    { label: 'Filters', icon: 'filter', act: 'stackviewfilters', tip: `Rules on a category’s parameters that colour, halftone or hide what they match in this view.${first}`, disabled: !view },
    { label: 'View templates', icon: 'template', act: 'stackviewtemplates', tip: `Saved settings a view follows or takes once.${first}`, disabled: !view },
  ]);
  fill(config, 'view', 'Create', [{ label: '3D view', icon: 'cube', act: 'go', a: '3d', pressed: S.screen === '3d' }]);
  fill(config, 'view', 'Windows', [
    { label: 'Switch views', icon: 'windows', menu: OPEN.map((open) => ({ label: viewName(open), act: 'vtab', a: open, pressed: open === curView() })) },
    {
      stack: [
        { label: 'Close other views', icon: 'closeviews', act: 'vcloseothers' },
        {
          label: 'User interface',
          icon: 'ui',
          menu: [
            { label: 'Properties', act: 'uipal', a: 'props', pressed: S.ui.props },
            { label: 'Project browser', act: 'uipal', a: 'browser', pressed: S.ui.browser },
            { label: 'Put the palettes back', act: 'dockreset' },
            { sep: 1 },
            { label: 'Larger text', act: 'pref', a: 'large', pressed: pref('large') },
            { label: 'High contrast', act: 'pref', a: 'contrast', pressed: pref('contrast') },
          ],
        },
      ],
    },
  ]);
  fill(config, 'man', 'Inquiry', [{ label: 'Warnings', icon: 'warn', act: 'warnlist', tip: 'The problems the model holds, as the server finds them.' }]);
  fill(config, 'mod', 'Select', [
    { label: 'Modify', icon: 'select', act: 'seltool', pressed: S.tool === 'select', tip: 'Stop the current tool and select elements. Esc does the same.' },
  ]);
  fill(config, 'mod', 'Properties', [{ label: 'Properties', icon: 'props', act: 'uipal', a: 'props', pressed: S.ui.props }]);
  return { config, places };
}

/**
 * A tool in use in a plan has a tab of its own, as in the other program (01-the-page.md section 6):
 * "Modify | Place <Thing>", holding the Modify tab's panels as they stand once every tool has added
 * its buttons, then the tool's own panels (its `tab()`, register.tools: its ways of drawing, its
 * modes). The options it changes from one use to the next are on the options bar under the ribbon
 * (core/options-bar.js). It comes first of the contextual tabs.
 */
function toolTab(config) {
  const tool = runningTool();
  if (!tool) return;
  const own = tool.tab?.() ?? {};
  const named = DTOOLS.architecture.find(([id]) => id === S.tool)?.[1] ?? TOOLNAME[S.tool] ?? S.tool;
  // The Select panel keeps only Modify, which puts the tool down: what it does to a selection
  // (Previous and the like) does not apply while a tool places.
  const kept = (panel) => (panel.label === 'Select' ? panel.items.filter((item) => item.act === 'seltool') : [...panel.items]);
  const modify = (tabOf(config, 'mod')?.panels ?? []).map((panel) => ({ ...panel, items: kept(panel) }));
  config.contextual.unshift({
    id: 'tool',
    key: `tool:${S.tool}`,
    group: 'Modify',
    label: own.label ?? `Place ${named}`,
    panels: [...modify, ...(own.panels ?? [])],
  });
}

/** The quick access bar's Undo and Redo: this person's own steps in the open model, from the server. */
function undoRedo() {
  const editable = Boolean(C.model) && !C.readOnly;
  const undo = editable && C.steps.undo;
  const redo = editable && C.steps.redo;
  return [
    { label: 'Undo', icon: 'undo', act: 'stackundo', kbd: 'Ctrl Z', disabled: !undo, tip: undo ? `Undo: ${stepWords(undo)}` : 'Nothing of yours to undo' },
    { label: 'Redo', icon: 'redo', act: 'stackredo', kbd: 'Ctrl Y', disabled: !redo, tip: redo ? 'Redo what you undid' : 'Nothing of yours to redo' },
    { sep: 1 },
  ];
}

/** Workshop's own tabs, from its page (demo/workshop/js/ui.js, WorkshopFrame), with its undo and redo. */
function workshop() {
  const frame = WSF();
  let state = null;
  try {
    state = frame?.state() ?? null;
  } catch {
    state = null;
  }
  const account = { label: 'Account', icon: 'user', act: 'account' };
  // Until Workshop's page has loaded, its Part tab is there with nothing in it yet.
  if (!state) return { tabs: [{ id: 'ws-home', label: 'Part', panels: [] }], contextual: [], quick: [], file: { label: 'File', items: [account] } };
  return {
    tabs: frame.tabs(),
    contextual: [],
    quick: [
      { label: 'Undo', icon: 'undo', kbd: 'Ctrl Z', disabled: !state.undo, tip: state.undo ? `Undo: ${state.undo}` : 'Nothing to undo', run: () => frame.undo() },
      { label: 'Redo', icon: 'redo', kbd: 'Ctrl Y', disabled: !state.redo, run: () => frame.redo() },
      { sep: 1 },
      { label: 'Close other views', icon: 'closeviews', act: 'vcloseothers' },
    ],
    file: { label: 'File', items: [...frame.file(), { sep: 1 }, account] },
  };
}

/** The core's entries that come after the tools' own (the order the page has always had). */
function coreAfter(config) {
  if (!tabOf(config, 'arch')) return;
  tabOf(config, 'man').panels.push(
    {
      label: 'Exchange',
      items: [{ label: 'Export IFC', icon: 'down', act: 'stackexportifc', tip: 'Download the open model as an IFC 4.3 file: its levels, walls and floors.', disabled: !C.model }],
    },
    {
      label: 'Types and parameters',
      items: [
        { label: 'Types', icon: 'family', act: 'stacktypes', tip: 'The types of a category: make, rename, copy and delete them, and edit their values.', disabled: !C.model },
        { label: 'Project parameters', icon: 'props', act: 'stackparams', tip: 'The parameters of this project: define one and choose the categories that have it.', disabled: !C.model },
        { label: 'Families', icon: 'family', act: 'stackfamilies', tip: 'The families of this model: load one from the library, make a door or window type from a spec, reload a family, or remove one that is not placed.', disabled: !C.model },
        { label: 'Levels', icon: 'elev', act: 'stacklevels', tip: 'The levels of this model: make, rename, move and delete them, and choose the one the plan shows.', disabled: !C.model },
      ],
    },
  );
  config.quick.push({ label: 'Default 3D', icon: 'cube', act: 'go', a: '3d' }, { label: 'Close other views', icon: 'closeviews', act: 'vcloseothers' });
}

/** A selected element's own Modify tab, in a plan: Delete and Deselect (a tool adds its own to it). */
function selectionTab(config) {
  const piece = C.elements.get(S.sel);
  if (!piece || C.readOnly || S.screen !== 'plan') return;
  const kind = piece.el.kind === 'wall' ? 'Walls' : piece.el.kind === 'door' ? 'Doors' : piece.el.kind === 'window' ? 'Windows' : 'Element';
  config.contextual.push({
    id: 'sel',
    key: `sel:${S.sel}`,
    group: 'Modify',
    label: kind,
    panels: [
      { label: kind, items: [{ label: 'Delete', icon: 'del', act: 'stackdelete', kbd: 'Delete' }] },
      { label: 'Selection', items: [{ label: 'Deselect', icon: 'x', act: 'deselect' }] },
    ],
  });
}

/** What is shown: a panel nothing filled is left out, and so is one of the places left with no panel. */
function shown(config, places) {
  const filled = (item) => !item.stack || item.stack.length > 0;
  for (const tab of [...config.tabs, ...config.contextual]) tab.panels = tab.panels.filter((panel) => panel.items.some(filled));
  config.tabs = config.tabs.filter((tab) => tab.panels.length || !places.has(tab));
  return config;
}

/** The live ribbon: Workshop's own tabs on its view, else the Architecture discipline's. */
function liveRibbon() {
  const { config, places } = DISC === 'workshop' ? { config: workshop(), places: new Set() } : architecture();
  // Each tool's own buttons (register.ribbons, under 1000).
  for (const entry of entries('ribbons')) if (entry.order < 1000) entry.ribbon(config);
  late.roomAreaRibbon(config); // the separation and area tools beside the room tool
  coreAfter(config);
  selectionTab(config);
  // A selection's or a tool's own entries, after the core's (register.ribbons, 1000 and over).
  for (const entry of entries('ribbons')) if (entry.order >= 1000) entry.ribbon(config);
  toolTab(config);
  return shown(config, places);
}

/** The entries of the ribbon now shown that run nothing on this page (none, when all is well). */
C.ribbonUnbacked = () =>
  unbacked(
    RB.cfg,
    pageRuns({
      commands: Object.fromEntries(Object.keys(ACT).filter((name) => name.startsWith('stack')).map((name) => [name, ACT[name]])),
      tools: Object.fromEntries(entries('tools').map((tool) => [`${tool.discipline}:${tool.id}`, tool.place ?? tool.press])),
      plans: [...FLOORV],
      screens: [...LIVE_SCREENS],
      open: [...OPEN],
    }),
  );

/** Every entry of the ribbon now shown, as `{ name, disabled }` (core/ribbon-check.js, shownEntries). */
C.ribbonEntries = () => shownEntries(RB.cfg);

export { liveRibbon };
