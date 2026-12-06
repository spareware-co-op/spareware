# A150: the two-browser test as one file a section

Part of the browser test's own build (issue 1484, piece A150; the saved states and the workflow's runs of one section are the next piece, A150a). Status: built in `server/tests/browser`.

## The question

The two-browser test was one file of 14,000 lines. A branch that added a section changed the one file, so every two branches conflicted at its end; a reader could not find a section; a failure named a line of a file nobody could hold in their head. How is it cut so that a section is a file of its own, the test still runs as one module in one scope, and nothing the test checks is changed?

## Decisions

1. **One file a section, run as one module.** `helpers.mjs` holds what every section shares (the prelude of the old file, its names exported); `sections/` holds one file a section, named by a key that orders it (four digits, then letters for one put between two) and words from its label. `parts.mjs` puts them together as one module (an import line for every name `helpers.mjs` exports, each file as it is, then the closing lines), so a section still uses what a section before it declared, and a started run (`START_AT`, `sections.mjs`) works as it did. The module is the old test line for line: the cut, run again on main's file, gives the committed files byte for byte, with the same counts of `check(` and `pass(`.
2. **Adding a section edits nothing else.** A new section is a new file; `split.mjs --move` carries a branch's sections from the old one-file test into files. It refuses in words, and writes nothing, what it cannot carry: a section main changed too, a change to the prelude, and a section the branch moved (its place among the others changed, even with its text the same). A file in `sections/` that is not a section's file is refused by name, never skipped.
3. **A saved state is stamped with `helpers.mjs` as well as the sections.** The sections import only names from `helpers.mjs`, so an edit to a helper changes none of their text, yet changes what every section does. The stamp (`testHash`) is a hash of the helpers' text and the test up to the end of the section the state was saved after; a state made before an edit to a helper is refused in words, with carried states or without.
4. **Nothing is left behind.** A run writes the module beside the test (`two_browsers.sections.mjs`) so Node finds the same modules. It is removed when the process exits by any way (a page error in `signIn` ends it with `process.exit(1)`, which skips a `finally`; Ctrl-C and a kill are turned into an exit), and git ignores it.
5. **The browser is closed, then the closing line says the checks passed.** As in the one-file test. The close goes with the closing line, so the last section's state is saved while the pages are open.

## Not done here

A section run alone on the seed or on a saved state, in the workflow, and the carried states' new rules: piece A150a. Packages: acorn (MIT), pinned in the test's `package.json`.
