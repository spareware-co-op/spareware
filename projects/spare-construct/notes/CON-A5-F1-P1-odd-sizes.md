# CON-A5-F1-P1: Column sizes of an odd number of grid steps, kept exact

**Status, 2026-11-30:** Decided for the build (piece A109). construct-columns' `Section` follows it; its [FORMAT.md](../crates/construct-columns/FORMAT.md) says so. It replaces one bullet of the [columns note](CON-A5-F1-P1-columns.md) ("Sizes are whole even numbers of grid steps").

## The question

A column stands centred on its point, so each face of a rectangle is half its width or half its depth from it. Construct's lengths are whole steps of the kernel's grid (1/6,400 mm, [the stored-units note](CON-A2-F3-P1-stored-units.md)), and half of an odd number of steps is a half step, which the grid does not hold. Until now a size of an odd number of steps was refused (`BadSize`, "a whole even number of grid steps, so that its centre is on a step"). Rebuilding a real model met it at once: sizes read from another program in feet land on the grid as an odd count about half the time, and four of one model's columns were refused for a size 78 nm from an even one. Rounding the size to an even count gets past the refusal and changes the column, so it is not the answer.

## The options

1. **Refuse an odd size** (as before): exact, and a real model cannot be held.
2. **Round the size to an even count**: every column builds, and its width, area, volume and mass are all one step off what its type says.
3. **Hold the corners in half steps**: the size and the centre exact, but the kernel builds on whole steps only, so every builder would have to round them again, and a body's vertex would not be a point of the grid.
4. **Build the section from its edges**: the size exact, the corners on whole steps, the column's point within half a step of its section's centre.

## The decision

Option 4. Every width, depth and diameter is any whole number of steps above zero and at most 5 m. The ring is worked out on whole numbers with each offset from the centre held in half steps (half a width is the width's own count of half steps). On a quarter turn the corners are exact on whole numbers, and a corner half a step off the grid lands on the step above it (toward plus x and plus y): both faces across an odd size are half a step off and both move the same way, so a rectangle's width and depth face to face, its section area (width times depth), its volume and its mass are exactly its type's, and so is a round section's diameter along each axis. The column's point is within half a step (78.125 nm, far inside the model's 0.01 mm tolerance) of its section's centre on each axis. Off the quarter turns each corner is the true corner rounded once, half away from zero, as every turned corner already was, within half a step and 2^-24 of a step.

An even size has no half step, so its ring is the one it always had, byte for byte: what the stored rows, the built bodies and the tests already hold does not change. The stored spelling of a size is unchanged; a size of an odd count, which a reader refused before, now reads.

Every reader takes the ring as before: the builders (both engines extrude it), the plan drawing, a room that the column bounds (its section is the room's hole, exact in square steps), the read-only quantities and the page. None of them reads the column's centre from its section.

## Why

- It is the rule a curtain wall's centred grid pattern already follows (construct-curtain's `grid`: the middle of an odd extent is half a step off the grid, so the whole pattern is put half a step up, its one rounding): one rounding of where something sits, never of how big it is.
- A size is what a schedule, a quantity take-off and a type's name are judged by; where a column's point sits within 78 nm of its centre is judged by nothing.
- Built on whole numbers it is the same on every machine, and the bodies stay on the grid.

## Elsewhere the same refusal stands

A size centred on a line is refused for an odd count in other places, each its own later piece: a wall located by its centre line or its core's centre line whose thickness (or core) is an odd number of steps (construct-walls' `HalfNotExact`); a curtain wall's mullion width and depth and its panel thickness (construct-curtain's `OddSteps`); and a door or window template's lengths it halves (construct-doorgen's rule 6, `Even`). Openings cut by the kernel and placed families already land a half step on the grid by a stated rule; there are no beams yet.
