# CON-A9-F1-P3: Auto dimensions choose references in one step; what they make is an ordinary dimension

**Status, 2026-12-05:** Decided for the build (piece A131, plan job 14.13). The crate `construct-dimensions` (`auto.rs`, the features `wall.centre` and `wall.end.*`), construct-api's `cloud::dimensions::auto` and the page's Auto Dimension tool follow it; the stored form is in the crate's [FORMAT.md](../crates/construct-dimensions/FORMAT.md#auto-dimensions).

## The question

Dimensioning a wall's openings one reference at a time is slow and easy to get wrong: a door missed, an end taken from the wrong wall, two references a hair apart that draw a zero segment. The plan job (14.13) asks for one step that dimensions a wall's openings, its faces or centres, a run of walls, or a grid, as strings that are as exact and as lasting as those made by hand (CON-A9-F1-P1), and that handle or refuse curved, stacked and curtain walls in plain words, never measuring them wrongly.

## The decisions

- **What one step makes is one ordinary dimension.** `dimension.auto` writes the same linear dimension record that `dimension.create` writes, with its references chosen and ordered by the server: nothing records how it was made. So it is drawn, picked, moved, edited reference by reference, equalized, styled and undone as any other, and it follows the model the same way: its values are measured each time it is read, never stored. One step is one undo step.
- **Three things to measure.** `openings`: along walls that run one way, each wall's doors, windows and openings (their centres or their two edges), the ends of its reference line, the walls that meet it (their faces, centres or reference lines, or none), and on request the grid lines that cross it. `walls`: across walls that run one way, each wall's faces, centre line or reference line, and on request the grid lines between the first and the last. `grid`: across a picked grid line, it and every straight grid line that runs with it. The string goes through the point the person clicks, along or across the walls.
- **The server chooses; the page only asks.** Which references, in what order, which are merged and what is refused is worked out once, in construct-api from the records as they are now. The page sends the picked walls (or grid line), the options and the point.
- **Order and merging are exact.** Every candidate's place along the string's line is an exact fraction (`num-bigint`, MIT OR Apache-2.0, pinned, as in piece A81). Places within 0.01 mm (64 steps) of the first of a run are one place, so no zero segment is drawn; one reference is kept there by a fixed rank (a grid line, then a wall, then a wall's own end, then an opening, then the first by name), so the same model always gives the same string.
- **Two new features, named so they survive a rebuild.** `wall.centre` is the line halfway between a straight wall's two finish faces; where that halfway line falls between two steps of the kernel's grid it is refused, naming the faces and the reference line instead, never rounded. `wall.end.start` and `wall.end.end` are the lines square to a wall through the ends of its reference line. Both are worked out from the wall's records each time, as the faces are. Equalizing moves a wall by its centre as by a face; a wall's end is refused there, in words (change the wall's length instead).
- **Ends a wall that meets covers are left out.** Where a wall that meets the run covers an end of it (the end lies between that wall's faces, measured on the run's own line), the meeting wall's faces stand for the end, so the string does not repeat a place inside that wall.
- **Walls that meet are those on the same base level whose lines meet** (construct-walls' rule, 0.01 mm) and that run another way. A wall parallel to the run is not one that meets it.
- **Curved, stacked and curtain walls are refused in words.** A curved wall has no straight line for a linear string to measure to; a stacked wall's parts stand at different places at different heights, so which face to take is not settled yet; a free curtain wall is not measured, and one embedded in a wall is measured as one of that wall's openings, from its place along the wall and its length. Where one of them meets the run, the refusal names it and says to leave the walls that meet out (`meeting` none). A curved grid line is never in a linear string. Walls that do not run one way, an argument the chosen kind does not read, fewer than two places to measure and more than 64 are refused too.

## Why

- Making an ordinary dimension keeps one kind of record, one drawing and one set of edits: nothing about an auto dimension can drift from a dimension made by hand.
- Choosing on the server, from the records, means two people get the same string from the same model, and the page holds no geometry rules of its own.
- Refusing a halfway centre line, a curved wall or a stacked wall is better than a number that is nearly right: a person can choose faces or a reference line instead, and the refusal says so.

## Not decided here

A string that updates itself when an opening is added later (it measures what it was made with, as a dimension made by hand does), dimensions to a stacked wall's parts, to a curtain wall's grid lines or mullions, along a curved wall (an arc length string), across walls in a section or an elevation, and to the openings of floors and roofs. Picking a run of walls by a window drawn across them (the person picks walls one by one). Rules kept as an office standard for what auto dimensions take: the options are chosen each time.

## The page

Auto Dimension is on the Annotate tab, in the Dimension panel. In a plan, the person picks walls (or one grid line), sets what the string measures and which parts of each in the tool's palette, and clicks an empty place: the server's string is drawn there in both pages and can be undone. Picks are numbered where they were clicked; Escape or the Clear button lets them go. The two-browser test's section "Auto dimensions" runs it in both pages.
