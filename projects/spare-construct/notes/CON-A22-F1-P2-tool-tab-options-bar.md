# CON-A22-F1-P2: A tool's own tab and the options bar

**Status, 2026-12-06:** Part built (plan job 25.28's first part). The frame is built for every tool: a tool in use in a plan shows its tab, "Modify | Place <Thing>", and the options bar under the ribbon names the tab shown and holds the tool's options. The wall tool is built to its sheet's part B (construct-standard 02) but for the lines named under "Not decided here". Every other tool's own panels and options (each sheet's part B), and each selection's "Modify | <Things>" tab with its own commands (each sheet's part E), come next. The frame is `app/core/options-bar.js` and `toolTab` in `app/core/ribbon.js`; the wall tool's running part is `app/tools/architecture/wall-draw.js`, its geometry `wall-shapes.js` (tried in Node by `server/tests/browser/check_wall_shapes.mjs`), and the two-browser test's section "The wall tool's tab and options bar" drives it.

## The question

The bar (construct-standard 00, part B) asks that a tool in use show its own tab, "Modify | Place <Thing>", holding its own panels (its ways of drawing and picking, its modes), and that the options which change from one use to the next sit on an options bar under the ribbon, never only in the properties palette where the other program puts them on the tab or the bar. The page had a tool tab holding Select and every tool's button, and each tool's options in the palette.

## The decisions

- **A tool registers its tab and its options.** `register.tools` takes two more fields: `tab()`, the tool's own `{ label, panels }`, and `options()`, what it puts on the options bar. The core asks the tool in use for both; a tool adds nothing to a shared list.
- **The tab is the Modify tab's panels, then the tool's own,** as the other program has it (read from it on 6 Dec: Select, Properties, Clipboard, Geometry, Controls, Modify, View, Measure, Create, then the tool's). The page copies its Modify tab's panels as they stand once every tool has added its buttons, so the tab grows with the Modify tab. Its name is "Place" and the tool's button name, or the tool's own (the Modify tools name theirs Move, Copy, Rotate, Mirror and Array). The old tool tab's list of every tool is gone: the other program's tool tab holds no other tools.
- **The options bar starts with the tab's name** ("Modify | Place Wall"; with a wall selected, "Modify | Walls", as read from the other program) and is drawn again with the ribbon, and whenever a tool asks after one of its options changes. A control keeps what is typed in it and a value sent but not answered, as the palettes do (`redraw`).
- **The wall tool's ways of drawing are geometry the page sends, the server's rules unchanged.** Line, rectangle, inscribed and circumscribed polygon, circle, start-end-radius arc, centre-ends arc and tangent end arc each give the walls they make as `wall.draw` edits, points in millimetres; the server rounds them and works out faces and joins. A closed shape is walked anticlockwise, so that every wall's right, its exterior by the server's rule, is outside.
- **Chain, Offset and Radius.** With Chain ticked the end of one wall starts the next. With an Offset, or Radius ticked, a chain keeps its last straight wall back until the next point, so the two meet where their offset lines cross, or round the corner with an arc of the radius; the wall kept back is drawn dashed and sent when the chain ends (the tool put down, or its point let go of). A wall's offset moves it to its exterior; a closed shape's moves it outward.
- **Height or Depth** draws up from the plan's level or down from it (Depth: the top on the plan's level, the base on the level picked or the typed depth below). **Join status** Disallow draws the wall with joins disallowed at both ends: `wall.draw` takes `allow` no, which writes what `wall.join.end` would at each end, in one edit (refused for a stacked wall, whose ends are not set that way).
- **The location lines are the server's.** The list of wall types gives every location line, its key and its name (construct-walls' order), and the walls category's number, which Edit Type opens the Types dialog on. Only values that differ from a wall's defaults are sent, so a wall drawn as before is stored as before.
- **What the next wall gets is on the palette under the type selector and Edit Type**: its thickness, location line, base, base offset, top and top offset or height. The level's options and the type grey out from the first point until the chain ends.

## Why

- A tool's tab and options belong to the tool: registered with it, they keep the core free of any tool's list (the golden rule's "expandable forever").
- Geometry kept on the page is only what the person picked, arranged; the server keeps every rule about walls, so a chain, a polygon or a fillet is checked exactly as a single wall is.

## Not decided here

- The wall gallery's fillet arc, ellipse, partial ellipse, pick lines and pick faces (job 28.3; pick faces 28.34), and the Placement panel (Place by room, Place by segment) and Join panel (Auto join, Auto join and lock), whose behaviour is to be confirmed in the other program first.
- The Level box the options bar has in a 3D view (walls drawn in 3D, job 25.10), and Esc once ending a chain and twice the tool (part C).
- The instance values of the palette the server does not take in `wall.draw` (room bounding, comments, mark and the like), set on the wall once placed.
- Every other tool's own panels and options, and each selection's tab and commands.
