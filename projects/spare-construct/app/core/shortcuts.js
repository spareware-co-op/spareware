// Keyboard shortcuts (construct-standard 01-the-page.md, 9.4): a command runs when its letters are
// typed, two as a rule (ZF), with no Enter. A command registers its own (register.shortcuts,
// core/registry.js): its id, its name, its letters (a command may have several, as Zoom to fit has
// ZF, ZE and ZX), `run()`, and `when()`, true while it can run (Zoom to fit while a 2D view is shown).
// Nothing here lists them: a tool's shortcut is in the tool's own file, and the shortcuts dialog and
// the command search (job 25.30) read these same entries.
//
// Letters count only when they are typed at the page itself: not into a box, a list or a text being
// edited, not with Ctrl, Alt or the Command key, not while a dialog is open, and not when a tool has
// already used the key (it called preventDefault). The letters typed so far are kept until they make a
// shortcut, or can no longer begin one (then the last letter may begin one afresh), or a second passes
// with nothing typed, as the well-known key-sequence libraries (Mousetrap, tinykeys) keep theirs. They
// are matched here, not by one of those libraries, because the table is the registry's and is read at
// every key: a tool loaded later, a command that cannot run in the view shown, and a person's own
// letters (25.30) take part with nothing bound again, which a library's fixed table of bindings does
// not give; and the page loads no code it does not hold itself.
//
// The matching is plain functions that touch nothing of the page; tests/browser/check_shortcuts.mjs
// runs them in Node. `listenForShortcuts()` joins them to the page, once, when the frame is taken over
// (core/frame.js).

import { entries } from './registry.js';

/** Letters typed further apart than this begin again. */
const PAUSE_MS = 1000;
/** A shortcut is one to three letters. */
const LETTERS = /^[A-Z]{1,3}$/;

/** A shortcut entry's letters, in capitals; anything that is not one to three letters is never typed. */
const lettersOf = (entry) => entry.keys.map((keys) => String(keys).toUpperCase()).filter((keys) => LETTERS.test(keys));

/** The [letters, entry] pairs of the shortcuts that can run now, in the registry's order. */
const tableOf = (list) => list.filter((entry) => !entry.when || entry.when()).flatMap((entry) => lettersOf(entry).map((keys) => [keys, entry]));

/**
 * After `letter` is typed with `sofar` typed before it: the letters kept (`sofar`) and the entry they
 * make (`made`, or null). Letters that make a shortcut run it and are cleared; letters that begin one
 * are kept; letters that can no longer begin one are dropped, and the last letter alone is tried
 * afresh (so "QZF" still makes ZF). The first entry with the letters wins.
 */
function typed(sofar, letter, table) {
  for (const start of [sofar + letter, letter]) {
    const made = table.find(([keys]) => keys === start);
    if (made) return { sofar: '', made: made[1] };
    if (table.some(([keys]) => keys.startsWith(start))) return { sofar: start, made: null };
  }
  return { sofar: '', made: null };
}

/**
 * The letter a key press gives the shortcuts, in capitals, or null: a letter key on its own, not held
 * down, not taken by a tool already, not with Ctrl, Alt or the Command key, not while typing in a box
 * (`typing`) or while a dialog is open (`dialog`). The letter is the one the key types (Z on a French
 * keyboard is where W is on an English one); on a keyboard whose letters are not Latin (Russian,
 * Greek) it is the Latin letter at that place on the keyboard, so the shortcuts work there too.
 */
function letterOf({ key, code, ctrlKey, altKey, metaKey, repeat, defaultPrevented }, typing, dialog) {
  if (defaultPrevented || ctrlKey || altKey || metaKey || repeat || typing || dialog || typeof key !== 'string') return null;
  if (/^[a-z]$/i.test(key)) return key.toUpperCase();
  if (/^\p{L}$/u.test(key) && /^Key[A-Z]$/.test(code ?? '')) return code.slice(3);
  return null;
}

// --- On the page ---

let sofar = '';
let lastAt = -Infinity;

/** Listens for shortcuts, once: on the window, so every tool's own listener has heard the key first. */
function listenForShortcuts() {
  window.addEventListener('keydown', (event) => {
    const typing = Boolean(event.target?.closest?.('input, textarea, select, [contenteditable]:not([contenteditable="false"])'));
    const dialog = Boolean(document.querySelector('[role="dialog"]:not([hidden])'));
    const letter = letterOf(event, typing, dialog);
    if (!letter) {
      // Shift on its own is how a capital is typed; any other key ends what was being typed.
      if (event.key !== 'Shift') sofar = '';
      return;
    }
    if (event.timeStamp - lastAt > PAUSE_MS) sofar = '';
    lastAt = event.timeStamp;
    const next = typed(sofar, letter, tableOf(entries('shortcuts')));
    sofar = next.sofar;
    if (next.made) {
      event.preventDefault();
      next.made.run();
    }
  });
}

export { PAUSE_MS, letterOf, lettersOf, listenForShortcuts, tableOf, typed };
