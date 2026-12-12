# CON-A4-F2-P4: Layer wrapping at free ends and at inserts

**Status, 2026-11-28:** Decided for the build (piece A91, job 6.1). **12 Dec 2026 (piece A241):** how far a turned layer runs, read from the other program (2027) on 54 walls and put right: at a free end by its priority against the far side's layers, at an insert to the wall's centre or the family's closure plane (below). The rule is construct-walls' `wrap` module (`turned`, pure, exact integers); the type's wrapping is stored with its layers ([construct-walls' FORMAT.md](../crates/construct-walls/FORMAT.md), version 2) and a wall's own choice over it in its record ([construct-model's FORMAT.md](../crates/construct-model/FORMAT.md), "Walls", `wrapping`); free ends are wrapped by the join rule (note [CON-A4-F2-P2-wall-joins](CON-A4-F2-P2-wall-joins.md)) and inserts by construct-regen's kernel builder. The layers and their wraps flag are [note CON-A4-F2-P1-wall-layers](CON-A4-F2-P1-wall-layers.md).

## The question

A layered wall's layers stopped flush at every free end and at every opening's sides. In real construction the finishes are turned round the end of a wall and returned into the reveal of a door or a window, so the frame's end is covered: a lining returns into the reveal, a cladding is turned round a free end. Job 6.1 had to settle which layers turn, where, how far, how that is set by the wall type and by a wall of its own, and how the turned layers meet the others without overlap or gap.

## The rule

Each layer has a flag, wraps or not (job 3.4; only a shell layer may wrap). The wall type says where its layers wrap: at free ends (none, exterior or interior) and at inserts (none, exterior, interior or both). Where its type wraps at ends, a wall's wrapping may be switched off at either end, as the other program's control by each end of a chosen wall (read from its 2027, 12 Dec 2026, piece A251): that end stops square, every layer flush, while the other turns as the type says (`wall.wrap`, `{element, at, wrap}`). A type that wraps nothing at ends refuses it in the other program's words, "End wrapping is disabled in wall type."; the switches outlast a change of the wall's type. Wrapping at inserts is the type's alone.

- A layer turns where its flag says it wraps and its side wraps there. A free end is a wall end where no joint is made (no wall meets it, or joins are not allowed there, or the rule leaves the joint unjoined). An insert is a door or a placed family's opening; a plain wall opening is a hole and never wraps.
- At a free end a turned layer runs across the end of every layer between it and the core, across the core, and on across the far side's layers to the inner face of the far side's outermost layer whose priority is the same as its own or stronger (1 the strongest); where the far side has none, to the core's far face. A membrane has no priority: it never stops a turn, and one that wraps is 0 thick and turns nothing. So a cladding (finish 1, priority 4) stops at the core's far face when the interior is a substrate (2) and a finish 2 (5), the substrate not covered, and covers that substrate when the interior finish is a finish 1; a finish 2 turned covers every interior layer inside the interior finish 2.
- At an insert every turned layer runs to its family's wall closure plane where the family has one (a window's, which keeps its distance from the wall's exterior face whatever the wall's thickness), else to the wall's centre (the step nearer the exterior when the wall is an odd number of steps thick): the wall's, not the core's. Whichever sides wrap and whatever layers lie between, it runs there: where both sides wrap, their turned layers meet there; where one does, every layer beyond it stays flush to the opening. A plane beyond the wall's faces is held to them.
- Wrapping layers on one side nest: the outermost turns first, the next turns inside it, and so on, each to its own depth but never farther than the one outside it. Every part of a layer is set back from the end or the opening's edge by the thicknesses of all the turned layers whose span across the wall holds it. Layers on a side that does not wrap, and a side's layers outside its wrapping layers, stop flush.
- At an insert the opening is set back in each layer along the wall at both jambs only; each turned layer's part is a box at each jamb, from the opening's sill to its head. Nothing turns at the head or the sill: the other program wraps only at the jambs (a section across its door's head and its window's head and sill shows every layer stopping square there). A turned part stops at the wall's base and top.

So the turned layers fill exactly what the set-back layers give up: the pieces of a wrapped end tile the wall's end, and at an insert the layers' volumes add up to the wall less the opening, exactly (construct-regen's kernel suite pins both).

```
 Exterior cladding c (wraps), cavity t, frame S (the core), lining i; a free end on the right,
 wrapped on the exterior:

   c c c c c c c c c c c c c|     the cladding runs to the end, and turns across the cavity
   t t t t t t t t t t t|c c|     and the frame to the frame's inner face;
   S S S S S S S S S S S|c c|     the cavity and the frame stop short by the cladding;
   i i i i i i i i i i i i i|     the lining is flush.
```

## Read from the other program

12 Dec 2026, its 2027, walls drawn by its programming interface on a fresh project from its metric template and their plan cut lines exported (its material volumes and its parts do not show wrapping); every case is a test in construct-walls' `wrap` module or its joins tests, or construct-regen's kernel suite:

- Free ends, 26 walls: a finish 1, a substrate or a thermal layer turned against far sides of a substrate, a thermal layer, a finish 1 or 2 and a membrane in different orders, each side; nested layers with different depths (the cladding over the far substrate, the substrate inside it to the core's face); a membrane wrapping (nothing turns) and one not wrapping in front of the core (crossed).
- Its wall is one solid in 3D, with its layers and their wrapping only in what a view cuts: a plan cut shows the jambs wrapped, a section across a head or a sill shows no wrapping, and a section along the wall through a jamb shows none either. Ours builds each layer as its own solid with the jambs' turned parts, so plans and sections across heads and sills draw as its do.
- Inserts, 28 walls: its door with no closure plane (to the wall's centre, a core off the centre showing it is the wall's, each side and both) and its fixed window with one (47 mm in from the exterior face in walls 240 to 320 mm thick, into a core, into a substrate, each side and both).
- Its own refusals: a core layer's wraps flag cannot be cleared (it is meaningless; ours refuses it set), a membrane with a thickness (`MembraneTooThick`), and from the core outward priority numbers may not fall.
- Where a turned layer and the layer it runs into share a material, with a layer that does not wrap between them, it draws no line between the two, so the turn looks as if it stops at the core's face; with different materials it runs on. The geometry is the rule above; the drawing of same-material joins is the cut drawing's, not this note's.

## Where the answer lives

- The type's wrapping: its `@system.wall` text, version 2, only when it wraps something; a type that wraps nothing keeps version 1, so every type made before keeps its bytes.
- A wall's own: its recipe argument `wrapping`, `{"off":[...]}`, the ends it is switched off at, only when it has one (construct-model's FORMAT.md).
- Derived: the regenerator fills the wall's recipe with `wrap` (its wrapping with each layer's flag and the core) when it wraps anything, so both builders and the page read one answer. A wall that wraps nothing is filled exactly as before.
- Free ends are among the joined pieces (the recipe's `joins`), so every builder that builds joined pieces builds them. Inserts are the kernel builder's: each layer's own cutters are in the body's `grown`, and each turned part is a piece of its layer in the body and the displays. The stand-in builds its one box as before.

## Angles

At a free end of a wall at an angle, each layer's corners are set back by the true distance along the wall rounded once to the grid, the same vector at every face, so the turned parts share their corners exactly with the layers they cover. At inserts, a wall at an angle hosts openings only with piece A83; its turned parts at an angle are the second half of job 6.1, with A83 on main.

## Not decided here

Wrapping round the openings of walls at an angle (with A83); a family's own wall closure plane (the family editor's reference plane setting, and the builder reading it: until a family can have one, every insert wraps to the wall's centre, as the other program does for a family without one); wrapping at a joint that is left unjoined beside another wall, where the turned layer meets that wall's face (today it turns as at any free end).
