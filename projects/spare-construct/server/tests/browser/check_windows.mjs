// View windows (app/core/windows.js, plan job 11.1d; construct-standard 01-the-page.md, section 3):
// where each tile goes when the open views are tiled, which screen shows a view, which tiles are
// live and which show a picture, the next view for Ctrl+Tab, and the words a hovered tab says. No
// browser needed. The page's own tiling is checked in the two-browser test's section "Tile views and
// Tab views: the plan and the 3D view side by side".
//
//   node check_windows.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const core = (file) => import(pathToFileURL(resolve(here, '../../../app/core', file)).href);
const { NARROW, gridOf, hoverWords, nextOf, screenOf, swallows, tilePlaces, tilesFor, tilesNow } = await core('windows.js');
const { entries } = await core('registry.js');

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// --- Where the tiles go ---
check('one view fills the area', same(tilePlaces(1), [{ row: 0, col: 0, span: 1 }]), JSON.stringify(tilePlaces(1)));
check('two views side by side', same(tilePlaces(2), [{ row: 0, col: 0, span: 1 }, { row: 0, col: 1, span: 1 }]), JSON.stringify(tilePlaces(2)));
check(
  'three views: two over one that reaches across both columns',
  same(tilePlaces(3), [{ row: 0, col: 0, span: 1 }, { row: 0, col: 1, span: 1 }, { row: 1, col: 0, span: 2 }]),
  JSON.stringify(tilePlaces(3)),
);
check('four views: two by two', same(gridOf(4), { cols: 2, rows: 2 }) && tilePlaces(4).every((p) => p.span === 1), JSON.stringify(tilePlaces(4)));
check('five views: three by two, the last reaching across two columns', same(gridOf(5), { cols: 3, rows: 2 }) && same(tilePlaces(5)[4], { row: 1, col: 1, span: 2 }), JSON.stringify(tilePlaces(5)));
for (let n = 1; n <= 12; n += 1) {
  const { cols, rows } = gridOf(n);
  const places = tilePlaces(n);
  const cells = new Set();
  for (const { row, col, span } of places) for (let c = col; c < col + span; c += 1) cells.add(`${row},${c}`);
  check(
    `${n} views fill a ${cols} by ${rows} grid with no gap and no overlap`,
    places.length === n && cells.size === places.reduce((all, p) => all + p.span, 0) && places.every((p) => p.row < rows && p.col + p.span <= cols) && cols * (rows - 1) < n,
    JSON.stringify(places),
  );
}
check('no views, no tiles', tilePlaces(0).length === 0 && same(gridOf(0), { cols: 0, rows: 0 }) && tilePlaces(-1).length === 0 && tilePlaces(1.5).length === 0, '');

// --- Which screen shows a view ---
const frames = { transport: 'transport', workshop: 'workshop' };
check('a plan, a section and an elevation are shown in the plan pane', ['plan:l1', 'plan:sec-VS-1', 'plan:sec-VE-1'].every((key) => screenOf(key, frames) === 'plan'), '');
check("Transport's view in its own frame", screenOf('plan:transport', frames) === 'transport' && screenOf('plan:workshop', frames) === 'workshop', '');
check('the 3D view in its own screen, a sheet in the sheet screen', screenOf('3d', frames) === '3d' && screenOf('sheet:A101', frames) === 'sheet', '');

// --- Which tiles are live ---
{
  const open = ['plan:l1', '3d', 'plan:l2', 'plan:transport'];
  const tiles = tilesFor(open, 'plan:l1', { plan: 'plan:l1', '3d': '3d', transport: 'plan:transport' }, frames);
  check(
    'with Level 1 active, it and the 3D view and Transport are live, and Level 2 is a picture (the plan pane shows Level 1)',
    same(tiles.map((t) => [t.key, t.screen, t.live]), [['plan:l1', 'plan', true], ['3d', '3d', true], ['plan:l2', 'plan', false], ['plan:transport', 'transport', true]]),
    JSON.stringify(tiles),
  );
  const from3d = tilesFor(open, '3d', { plan: 'plan:l2', '3d': '3d' }, frames);
  check(
    'with the 3D view active, the plan pane stays live with the plan it showed last, and the other plan is a picture',
    same(from3d.map((t) => t.live), [false, true, true, false]),
    JSON.stringify(from3d),
  );
  check('a view never shown in its screen is a picture', tilesFor(['plan:l1', '3d'], 'plan:l1', {}, frames)[1].live === false, '');
}

// --- Ctrl+Tab ---
const open = ['plan:l1', '3d', 'plan:l2'];
check('Ctrl+Tab goes to the next view', nextOf(open, 'plan:l1', 1) === '3d' && nextOf(open, '3d', 1) === 'plan:l2', '');
check('from the last, round to the first', nextOf(open, 'plan:l2', 1) === 'plan:l1', '');
check('Ctrl+Shift+Tab goes back, round from the first to the last', nextOf(open, 'plan:l1', -1) === 'plan:l2' && nextOf(open, 'plan:l2', -1) === '3d', '');
check('with none open, nowhere; from a view not open, the first', nextOf([], 'plan:l1', 1) === null && nextOf(open, 'sheet:A1', 1) === 'plan:l1', '');

// --- Hovered ---
check('a hovered tab says the model and the view', hoverWords('House', 'Level 1') === 'House : Level 1', hoverWords('House', 'Level 1'));
check('with no model open, the view', hoverWords(undefined, 'Start') === 'Start', '');

// --- Tiled or tabs ---
check('Tile views on, a wide window and a view open: tiles', tilesNow(true, false, 2), '');
check('a narrow window keeps tabs, Tile views on or not', !tilesNow(true, true, 2) && !tilesNow(false, true, 2), '');
check('no view open, or Tile views off: tabs', !tilesNow(true, false, 0) && !tilesNow(false, false, 2), '');
check('narrow is 640 px wide or less', NARROW === '(max-width: 640px)', NARROW);

// --- The press that activates a view ---
check("its own mousedown, mouseup and click are not the view's", ['mousedown', 'mouseup'].every((kind) => swallows(true, kind, 0)) && swallows(true, 'click', 1), '');
check('a click made from the keyboard (detail 0) always reaches the page', !swallows(true, 'click', 0), '');
check('with no press held, nothing is taken', ['mousedown', 'mouseup', 'click'].every((kind) => !swallows(false, kind, 1)), '');

// --- The shortcuts ---
const shortcuts = new Map(entries('shortcuts').map((entry) => [entry.id, entry]));
check('Tile views is WT', JSON.stringify(shortcuts.get('tile-views')?.keys) === '["WT"]', '');
check('Tab views is TW', JSON.stringify(shortcuts.get('tab-views')?.keys) === '["TW"]', '');

console.log(`check_windows: ${passed} checks passed`);
