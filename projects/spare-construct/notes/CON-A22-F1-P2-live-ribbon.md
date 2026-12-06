# CON-A22-F1-P2: The live page's ribbon, built only from real things

**Status, 2026-12-06:** Built (piece A154, plan job 25.22's first part). The ribbon is `app/core/ribbon.js`; the check is `app/core/ribbon-check.js`, tried in Node by `server/tests/browser/check_ribbon_real.mjs` and asked of the page in the two-browser test's section "The ribbon holds only real commands". Each tool's tab and the options bar (job 25.28), two-letter shortcuts, command search and a section that presses every button (the rest of 25.22) come next.

## The question

The browser page was laid out on the demo's mock-up, and its ribbon was the mock-up's own (`ribbonCfg` in `demo/index.html`), with the page's buttons put in beside it or over a sample of the same name. A person using the page met buttons that changed only sample data, opened a screen the page does not have, or placed what no tool places: a second Component button holding doors and windows beside the real Component tool, a Grids switch that stayed pressed, a Window button with no window tool, tag, schedule, sheet, clash and version buttons that said "not connected". The bar (construct-standard 00, section 5) says never: a mock-up or sample entry on the live page, or a button that does nothing.

## The decisions

- **The page builds its own ribbon and reads none of the mock-up's.** `liveRibbon()` lays out the places (the tabs, and the panels the core fills or a tool looks for by name), the core puts in its own commands (the plan views and the 3D view, linking a model, loading a family, sharing, the open view's Visibility, Filters and View templates, the Manage dialogs, Warnings, the quick access bar's Undo and Redo, Export IFC, Account, a selection's Delete and Deselect), and each tool adds its own buttons through `register.ribbons`, as every tool but four already did. The wall, door, room and dimension tools now add theirs too. A panel or a tab that nothing filled is left out (the Analyze tab, today); the Add-ins tab comes back with the first add-in that brings a button.
- **The demo page keeps its own ribbon.** Only the live page changed; the mock-up still shows the whole program as it is meant to be.
- **What a view shows is the view's own setting.** The mock-up's Grids switch and its Visibility menu of categories are gone; categories are shown and hidden in the open view's Visibility dialog (View tab, Graphics panel), which the server keeps per view. Grids and reference planes, which the page draws itself in a plan, follow it too: the server's list of views gives each view's hidden categories (`hidden`, its template's included part folded in, left out when none is), and the page leaves out a datum whose `@category` the open view hides, a linked model's as well. The mock-up's switch state (`S.cats`) is read nowhere in the live page's code now.
- **The check is a rule, not a list of names.** An entry runs something real when it has its own `run` function (Workshop's tools), a page command the page defines (`ACT.stack...`), or a kept frame command with an argument the page has: a plan it draws, a view tab that is open, a screen it shows (plan and 3D), a registered tool. Everything else is named, with where it is and what it would run. So a new mock-up entry fails the test whatever it is called, and a new real command passes with no list to change.
- **The four area tools register as tools** (room separation, area, area boundary, pick walls). They always were real (their clicks are taken before the plan's); registering them is what lets the rule find their buttons backed.
- **Workshop's tabs keep only what runs.** The buttons that waited for a kernel piece (disabled, saying which) are off its ribbon; the part's properties list what waits for the kernel, as they did already.
- **The Modify tools fill the Modify tab's Modify panel themselves**, in stacks of three in the order they register, rather than taking over the mock-up's buttons of the same names; the Section and Elevation tools add their buttons to the View tab's Create panel the same way.

## Why

- A ribbon made of the mock-up with real buttons patched in can only stay honest by someone noticing each sample button; one made from what registers cannot show a sample button at all.
- A rule over what the page has, rather than a list of allowed names, keeps the check true as tools are added, and keeps it pure, so Node tries it on made-up ribbons with no browser (the page-checks job) and the page asks it of the ribbon it shows.

## Not decided here

- The quick access bar's full list and the tabs' full panels as the standard lists them (01-the-page.md, section 1): this piece only takes away; what is added comes with each tool's sheet.
- Each tool's own tab and the options bar (job 25.28), shortcuts and their editor, command search (25.22's later parts).
- A section that presses every button and checks what each does (25.22's later part; CON-A19-F1-P8, the headless coverage test, asks the same of the commands).
