// Keyboard shortcuts (app/core/shortcuts.js; construct-standard 01-the-page.md, 9.4): letters typed
// one after another make a command's shortcut and run it, letters that cannot begin one are dropped, a
// key counts only when it is a letter typed at the page itself, and the zoom shortcuts the standard
// gives (01-the-page.md, section 2) are registered with its letters. No browser needed. The page's own
// typing of them is checked in the two-browser test's section "Wheel zoom, middle-button pan and zoom
// to fit, in a plan and a section".
//
//   node check_shortcuts.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const core = (file) => import(pathToFileURL(resolve(here, '../../../app/core', file)).href);
const { letterOf, lettersOf, tableOf, typed } = await core('shortcuts.js');
const { entries } = await core('registry.js');
await core('nav2d.js'); // registers the zoom shortcuts
await core('windows.js'); // registers Tile views and Tab views

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};

// --- Letters typed one after another ---
const fit = { id: 'fit' };
const all = { id: 'all' };
const wall = { id: 'wall' };
const other = { id: 'other' };
const table = [['ZF', fit], ['ZE', fit], ['ZA', all], ['WA', wall], ['ZF', other]];
const after = (letters) => {
  let state = { sofar: '', made: null };
  const made = [];
  for (const letter of letters) {
    state = typed(state.sofar, letter, table);
    if (state.made) made.push(state.made.id);
  }
  return { sofar: state.sofar, made };
};
check('Z begins a shortcut and is kept', JSON.stringify(after('Z')) === JSON.stringify({ sofar: 'Z', made: [] }), JSON.stringify(after('Z')));
check('Z then F makes ZF and runs it, and nothing is kept', JSON.stringify(after('ZF')) === JSON.stringify({ sofar: '', made: ['fit'] }), JSON.stringify(after('ZF')));
check('a command with several shortcuts runs on each (ZE)', after('ZE').made.join() === 'fit', '');
check('the first entry with the letters runs, not a later one', after('ZF').made.join() === 'fit', '');
check('ZF typed twice runs twice', after('ZFZF').made.join() === 'fit,fit', '');
check('a letter that begins nothing is dropped', JSON.stringify(after('Q')) === JSON.stringify({ sofar: '', made: [] }), '');
check('a letter that cannot follow is dropped with what came before it (ZQ)', JSON.stringify(after('ZQ')) === JSON.stringify({ sofar: '', made: [] }), '');
check('a letter that cannot follow, but begins a shortcut, begins it afresh (ZWA makes WA)', after('ZWA').made.join() === 'wall', JSON.stringify(after('ZWA')));
check('a stray letter before a shortcut does not stop it (QZF makes ZF)', after('QZF').made.join() === 'fit', '');
check('nothing runs on an empty table', typed('', 'Z', []).made === null && typed('', 'Z', []).sofar === '', '');

// --- Which keys count ---
const key = (k, more = {}) => ({ key: k, code: `Key${k.toUpperCase()}`, ctrlKey: false, altKey: false, metaKey: false, repeat: false, defaultPrevented: false, ...more });
check('a letter counts, in capitals', letterOf(key('z'), false, false) === 'Z', '');
check('a capital counts as its letter', letterOf(key('Z'), false, false) === 'Z', '');
check('with Ctrl it does not (Ctrl+Z is undo)', letterOf(key('z', { ctrlKey: true }), false, false) === null, '');
check('nor with Alt', letterOf(key('z', { altKey: true }), false, false) === null, '');
check('nor with the Command key', letterOf(key('z', { metaKey: true }), false, false) === null, '');
check('nor while the key is held down', letterOf(key('z', { repeat: true }), false, false) === null, '');
check('nor when a tool has used the key already', letterOf(key('z', { defaultPrevented: true }), false, false) === null, '');
check('nor while typing in a box', letterOf(key('z'), true, false) === null, '');
check('nor while a dialog is open', letterOf(key('z'), false, true) === null, '');
check('a figure is no letter', letterOf({ ...key('1'), code: 'Digit1' }, false, false) === null, '');
check('Enter is no letter', letterOf({ ...key('Enter'), code: 'Enter' }, false, false) === null, '');
check('on a keyboard with Russian letters, the key where Z is counts as Z', letterOf({ ...key('я'), code: 'KeyZ' }, false, false) === 'Z', '');
check('a French keyboard\'s é, on the key of a figure, is no letter', letterOf({ ...key('é'), code: 'Digit2' }, false, false) === null, '');

// --- A shortcut's letters, and the table of those that can run now ---
check(
  'letters are one to three, in capitals; anything else is never typed',
  lettersOf({ keys: ['zf', 'ZE', 'Z-F', 'ZFXQ', '', 'M'] }).join() === 'ZF,ZE,M',
  lettersOf({ keys: ['zf', 'ZE', 'Z-F', 'ZFXQ', '', 'M'] }).join(),
);
const can = { id: 'can', keys: ['AB'], when: () => true };
const cannot = { id: 'cannot', keys: ['CD'], when: () => false };
const always = { id: 'always', keys: ['EF', 'GH'] };
check(
  'the table holds the shortcuts that can run now, each of their letters',
  JSON.stringify(tableOf([can, cannot, always]).map(([letters, entry]) => `${letters}:${entry.id}`)) === JSON.stringify(['AB:can', 'EF:always', 'GH:always']),
  '',
);

// --- The zoom shortcuts the standard gives, registered with its letters ---
const registered = new Map(entries('shortcuts').map((entry) => [entry.id, entry]));
for (const [id, letters] of [
  ['zoom-to-fit', 'ZF,ZE,ZX'],
  ['zoom-all-to-fit', 'ZA'],
  ['zoom-in-region', 'ZR,ZZ'],
  ['zoom-out-by-two', 'ZO,ZV'],
  ['previous-pan-zoom', 'ZP,ZC'],
]) {
  const entry = registered.get(id);
  check(`${id} is registered with ${letters}`, Boolean(entry) && lettersOf(entry).join() === letters, entry ? lettersOf(entry).join() : 'not registered');
  check(`${id} runs only where it can (a 2D view shown)`, typeof entry?.when === 'function', '');
}
const taken = new Map();
for (const entry of entries('shortcuts')) {
  for (const letters of lettersOf(entry)) {
    check(`no two commands have the letters ${letters}`, !taken.has(letters), `${taken.get(letters)} and ${entry.id}`);
    taken.set(letters, entry.id);
  }
}

console.log(`check_shortcuts: ${passed} checks passed`);
