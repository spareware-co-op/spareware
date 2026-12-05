# CON-A7-F3-P2: voids, what a family cuts from its host and from what it is told to cut

Part CON-A7-F3-P2 (hosted families) of [FEATURES.md](../FEATURES.md), its rest: job 14.17 of the build plan (face-hosted and void families). Status: the recipe format, its checker and the solving of a void are built in `construct-families` (piece A141: `voids` in the recipe, the `ceiling` host, `voids()`, `SolvedVoid::upright`, `Prism`). The cuts themselves, the commands and the page are the pieces that follow (below, "Not done here, in order"). The stored form is [construct-families' format](../crates/construct-families/FORMAT.md), "Hosting" and "Voids". It follows [note CON-A7-F3-P2-hosted-families](CON-A7-F3-P2-hosted-families.md) (a door's opening in its wall) and [note CON-A4-F3-P1-any-angle](CON-A4-F3-P1-any-angle.md) (each point worked out exactly and rounded once).

## The question

A door or a window declares a wall and the opening it cuts through it. An architect's model holds much more that cuts: a recessed light in a ceiling, a floor waste, a set-down in a slab, a recess pocket in a floor or a niche in a wall's face, and families that are only a cut (a void placed in the model and told which elements to cut). The recipe format said a family could be hosted on a floor or a face, but not what it cuts there, and had no way to hang from a ceiling. What does a recipe declare, in one way for all of these; how is it solved; and in what form is it handed to the builders so that a cut at any angle is exact on the grid, with the engine as it is?

## Decisions

1. **One declaration: `voids`.** A recipe has an optional list of voids, each written as an extrusion is: a closed loop of lines in a sketch, swept along the sketch plane's normal from `start` to `end`, with no holes, no material and nothing drawn. The same list serves every case. A hosted family's voids are cut from its host wherever the two overlap; a placed family's voids are also cut from every element it is told to cut; a family hosted on nothing that has voids is a void family. A wall's opening stays the `opening` it has always been (through the whole thickness, by the door's rules): voids add to it and replace nothing.
2. **Depth is the void's own length.** A void deeper than what it cuts goes through it; one shallower leaves a recess. So a hole and a recess are one thing, and a depth that each placed copy holds (an instance's parameter, the example's `cut_depth`) makes the same family a floor waste through a slab or a pocket in it. No "through" flag is needed, and the part of a void outside its host cuts nothing.
3. **Three level hosts and the frames they give, all upright.** `floor`: the family stands on the top face of a floor or a roof, its origin on that face, so what lies below its `z = 0` is in the floor. `ceiling` (new): it hangs from the underside of a ceiling, a floor or a roof, its origin on that face and its z still up, so what lies above `z = 0` is in the ceiling. `face`: its back on `y = 0` against a face (a wall's side, as the wall cabinet and the basin already hang), so what lies behind `y = 0` is in the element. Every family is built with its z up: none is tipped over, so nothing new is asked of the evaluator, and a ceiling light is drawn the way it hangs.
4. **Both are additive changes to format 1.** `voids` is optional and written only when the family has one (an empty list does not read, so one recipe is never two texts); `ceiling` is one more word for `host`. Every recipe that read before reads the same, writes the same bytes and keeps its content id: the three examples' pinned content ids did not move.
5. **Solved without an engine.** `voids()` solves each void's sketch at a type's values exactly as a step's sketch is solved (the same limits; a void's corners count against the result size) and gives its outline in its sketch's two coordinates between the two heights it lies between along its plane's normal, in the family's frame. A placed copy's own values take part, as for an opening.
6. **Cut as upright prisms.** What a builder is handed is never the void as written but the upright prisms it is made of (`SolvedVoid::upright`): a void on a level plane is one prism, its outline between its two heights; a void on an upright plane whose every edge runs along one of its sketch's axes is cut into upright boxes exactly as a seated solid's upright profile already is (the same cells), each a level rectangle as deep as the void. Why: an upright prism keeps every face flat wherever its corners are put. A family at any angle has each corner of each prism put through its seat and rounded once (`Prism::seated`; a quarter turn is exact, `Prism::turned`), and a prism cut from layers whose faces are level (a floor, a ceiling, a flat roof) leaves no corner but its own, which are grid points. The engine behind the seam meshes no other vertex (the any-angle note, decision 9), so this is what makes a recess at any angle buildable today. A prism's outline always runs anticlockwise seen from above, however the loop was drawn.
7. **A document takes a family only if its voids solve and stand upright**, for every type it names (`loadable`), so a family that could not cut is refused when it is loaded, naming the type and the void, never later at a placed copy.

## Refused, each naming the void and why

- A void that starts and ends at one height (`NoThickness`), an outline that is not one closed loop (`NotALoop`), a key two voids share (`Duplicate`), a missing sketch, a sketch that does not solve at these values, a formula refused, a limit reached.
- An outline with no area (`NoArea`).
- A void on an upright plane with a sloped edge (`VoidNotSquare`): it has no upright prisms. Interim, below.
- By the checker, at its place in the document: a void's key used twice, a sketch that is not there, a profile that is not a closed loop of the sketch's lines, a height that is not a length formula.

## Interim

- **A void on an upright plane has square edges.** A sloped edge there (an arched niche, a sloped duct) would have to be cut as it is written, and a cut whose faces are neither level nor upright leaves vertices off the grid at any angle off the quarter turns, which the engine today does not mesh; nor can the kernel's `Engine` interface turn a solid once it is made. Replaced with the seated upright profiles' rule (the any-angle note, "Interim") when the exact kernel's engine does both: every void is then cut as written. A void on a level plane takes any outline of lines today.
- **Outlines are lines.** A round void is a polygon, as every profile in the format is, until the format's profiles take arcs.

## Not done here, in order

1. Cutting: a family placed on a floor, a ceiling or a flat roof, its voids cut from its host's layers and the cut following it when it moves or turns, at any angle (construct-regen, construct-api's family commands); then a recess in a wall's face; then void families cutting the elements they are told to cut. Each records what its builder cannot cut yet in the interim register.
2. A host with a sloped face (a sloped floor, a roof's slope): an upright prism through a sloped layer needs the layer's faces cut at heights that are not grid points, which is not built exactly yet.
3. The page: placing on a floor or a ceiling, telling a void what to cut, and the library's own recipes (a floor waste, a recessed light, a set-down, a pocket).

## Risks

- An upright void that is not one rectangle is several boxes that share sides; a builder that cuts each as a hole of its own must treat neighbours as one cut.
- A void's outline that crosses itself is not refused here: on a level plane it is refused where it is cut (the host's boundary check takes no such loop), and on an upright plane it is cut by the even-odd rule.
