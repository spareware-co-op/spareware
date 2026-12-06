// Two real browsers on the real page: separate sign-ins, real mouse drags. Needs the stack running
// on a fresh seed; scripts/run-browser-test.sh sets that up. What it reads from the environment
// (STACK_URL, BROWSER, STACK_KILL, STACK_START, SHOTS, STACK_GEOMETRY) is at the top of helpers.mjs.
//
// The test is helpers.mjs, the helpers every section shares, and the sections, one file each in
// sections/, run in the order of their files' names as one module, so a section uses what a section
// before it declared (parts.mjs says how; split.mjs cut them from the one file this test was).
// A new section is a new file in sections/: nothing else is edited to add it.
//
// One section on its own, or the state each section leaves saved: see sections.mjs, which runs
// every run. With neither SAVE_SECTIONS nor START_AT set, every section runs, in order.
//   SAVE_SECTIONS=<folder>  after each section, save the state it leaves
//   START_AT=<label>        start at that section, on the state saved after the one before it
//   ONLY=1                  with START_AT: that section alone       START_AT=?  lists the sections
//   STOP_AT=<label>         with START_AT: run from it through that section
//
// Each section's heading is followed by a "// Covers:" comment: the paths of the program the section
// tests, from projects/spare-construct/ ('app/...', 'crates/...', 'server/src/...'; a path that ends
// in '/' is a folder; one that starts with '/' is from the repository's root), on one line or more
// (a line after the first starts with "//  "). A change to one of them runs the test in the workflow
// from that section to its end (select.mjs says how sections are chosen). A new section needs its own
// Covers line, and a Covers path must name something in the repository, or the workflow fails.
import { runSections } from './sections.mjs';

await runSections();
process.exit(0);
