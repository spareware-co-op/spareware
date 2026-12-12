# Floor types and floors, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [element types format](../construct-types/FORMAT.md) whose system block a floor type fills, the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a floor uses unchanged, the [levels format](../construct-levels/FORMAT.md) whose tie it carries and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/stored.rs`](src/stored.rs), [`src/floor_type.rs`](src/floor_type.rs), [`src/boundary.rs`](src/boundary.rs) and [`src/floor.rs`](src/floor.rs) are the reader library; the decisions behind it are in [the floor note](../../notes/CON-A4-F4-P1-floor-from-boundary.md), and those behind a sketched outline, a slope and slab edges ([`src/shape.rs`](src/shape.rs)) in [the slope note](../../notes/CON-A4-F4-P1-floor-slope-and-edges.md).

## A floor type

A floor type is a type record of category `500` (floors) whose system block has the owner tag `floor`: the `props` key `@system.floor` holds the text below, and construct-types stores it untouched. Its `@params` lists no parameter of its own yet.

Compact JSON, no spaces, the fields in exactly this order:

| Field | Value |
| --- | --- |
| `version` | `1` |
| `layers` | The layers from the top face (first) down to the bottom face (last), each as below |

| Layer field | Value |
| --- | --- |
| `function` | `structure`, `substrate`, `thermal` (insulation or an air space), `finish`, `finish_2` or `membrane`: a wall layer's, with the same join priorities; or `structural_deck` (a floor type's own, piece A300: priority 1, and it may be 0 thick) |
| `thickness` | A length in construct-params' stored spelling, `length:q0:<steps>` (steps of the length grid, 6,400 to the millimetre; `length:q0:320000` is 50 mm): never below 0, always 0 for a membrane, and 0 otherwise only for a structural deck |
| `material` | The material's permanent ID ([construct-materials](../construct-materials/src/material.rs)) |

```json
{"version":1,"layers":[{"function":"finish","thickness":"length:q0:320000","material":"screed-cement"},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular"}]}
```

A text that breaks a rule is refused, never repaired: it is the JSON above with no other field, spacing or order; the version is one this reader knows; at least one layer; every thickness a length in its one spelling, not below 0, and 0 only for a membrane; at least one layer thicker than 0; the layers add up to at most 10 m. Writing what was read gives the same bytes. The total thickness and the depth of each layer face are worked from the text each time and never stored.

**A variable layer** (job 14.15, [the shape note](../../notes/CON-A4-F4-floor-shape-editing.md)): a type with one is version `2`, that layer carrying `"variable":true` after its `material`; at most one layer, never a membrane. A type without one is version `1`, byte for byte as above; version 1 with a variable layer, or version 2 with none or two, is refused. Only a shape-edited floor reads it.

```json
{"version":2,"layers":[{"function":"finish","thickness":"length:q0:320000","material":"screed-cement","variable":true},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular"}]}
```

**The core** (piece A250, as the other program's two Core Boundary rows): a type's core runs from its first structure layer to its last, or is the whole stack when no layer is structure, unless the type says otherwise. A type whose core is not that one is version `3`, `"core":[<top>,<bottom>]` after the `version`: `top` is the number of layers above the core and `bottom` the index of the first layer below it, `top` before `bottom`, `bottom` at most the number of layers, and some core layer thicker than 0; its layers as in version 1 or 2, a variable layer or none. A version 1 or 2 text has the structural core and no `core`; a version 3 text without `core`, or whose core is the structural one, is refused (it is not in its one spelling).

```json
{"version":3,"core":[0,2],"layers":[{"function":"finish","thickness":"length:q0:320000","material":"screed-cement"},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular"}]}
```

**Layer flags** (piece A300, as the other program's Edit Assembly has a Wraps and a Structural Material tick on each layer): unless a type says otherwise, no layer wraps and the core's first structure layer gives the type's structural material (none when the core has no structure layer). A type whose flags are not those is version `4`: every layer says its flags after its `material` (and after `"variable":true` on its variable layer), `"wraps":true` on a layer that wraps and `"structural":true` on the one layer giving the structural material, none when no layer gives it; `"core"` after the `version` as in version 3 when the core is not the structural one; a variable layer or none. A core layer never wraps, the structural layer is a core layer, and at most one layer gives it. A version 1, 2 or 3 text with a flag, or a version 4 text whose flags are the ones a type has unless it says otherwise, is refused (it is not in its one spelling). The flags are kept for the type; what a floor layer's Wraps changes in the floor is not built yet.

```json
{"version":4,"layers":[{"function":"finish","thickness":"length:q0:320000","material":"screed-cement","wraps":true},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular","structural":true}]}
```

## A floor

A floor is an element record like any other, of the floors category:

| Field | On a floor record |
| --- | --- |
| `kind` | `floor` |
| `level`, `placement`, `references` | `0`, `{"x":0,"y":0,"z":0}`, `[]`: the boundary's corners are where the floor is |
| `recipe` | `{"owner":"construct","schema":1,"op":"floor","op_version":1,"args":{"boundary":<the boundary>,"layers":{"type":"layers"}}}` |
| `props` | `@category` `500`, `@type` its floor type's ID, and its tie: `@level` and `@level.offset` (construct-levels) |

**Where it sits.** Its top face stands at its level's elevation plus its offset, and its layers hang below in order: in its own frame the top face is at `z = 0` and the bottom face at `z = -T`, `T` its type's total thickness.

**The boundary** is `{"version":1,"sketch":<sketch>,"outer":[<edge>, ...],"holes":[[<edge>, ...], ...]}`:

| Field | Value |
| --- | --- |
| `version` | `1` |
| `sketch` | The sketch solver's sketch (construct-solver's `Sketch`), as it writes itself: `points` (each `{"x":<steps>,"y":<steps>}`, numbered from 0 in order, as drawn), `lines` (each `{"start":<point>,"end":<point>}`), `constraints` (construct-solver's constraints as it writes them, `[]` for a floor drawn without any) and `curves` (only when there are arcs) |
| `outer` | The outer loop's edges in order, each ending where the next starts and the last where the first starts |
| `holes` | Each hole's edges, the same way; `[]` when there is none |

An edge is `{"id":"<edge ID>","line":<line>}`, or `{"id":"<edge ID>","arc":<curve>,"reversed":<true or false>}` for an arc, which version 1 holds and refuses (see below). An edge ID is a permanent ID unique in the floor: it names the floor's side face along that edge.

A 4 m by 3 m right triangle tied 20 mm below level `L-1`, its edges `a`, `b` and `c` (in the record, every JSON object's keys are in sorted order, as construct-model writes a recipe's arguments):

```json
{"id":"F-1","document":"DOC-1","kind":"floor","name":"Ground floor","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"floor","op_version":1,"args":{"boundary":{"holes":[],"outer":[{"id":"a","line":0},{"id":"b","line":1},{"id":"c","line":2}],"sketch":{"constraints":[],"lines":[{"end":1,"start":0},{"end":2,"start":1},{"end":0,"start":2}],"points":[{"x":0,"y":0},{"x":25600000,"y":0},{"x":0,"y":19200000}]},"version":1},"layers":{"type":"layers"}}},"props":{"@category":"500","@level":"L-1","@level.offset":"length:q0:-128000","@type":"floor-slab"},"references":[]}
```

**A sketched floor.** A sketch with constraints is solved by construct-solver (its `solve`, the solver family recipes use, from the points as drawn, within its default budget), and the floor's corners are the solved points, never the drawn ones; a sketch with none is its own solution. The stored points stay as drawn, so the same stored boundary always solves to the same corners; a dimension changed (a distance, a point's distance from a line, a radius or a diameter) is the same sketch with that constraint's steps changed and the points drawn where the last solve put them.

A boundary that is not exactly as written is refused, never repaired; and one that breaks a rule is refused in words naming the loop and the edge: no arc edge (for now: the engine seam's extrusion takes polygons only); every edge a line the sketch has, no two edges with one ID or one line; nothing in the sketch on no edge; a sketch with constraints that the solver solves (over-constrained, not converged, out of work or refused at rounding is refused with the solver's reason); each loop, as solved, at least three edges, closed, none of no length, crossing or touching nothing of itself; every hole wholly inside the outer loop touching nothing of it; no two holes overlapping, touching or one inside the other.

## A sloped floor, and slab edges

A floor with a slope arrow or slab edges is the same record with `op_version` `2` and one or both of these in its recipe's `args` beside `boundary` and `layers`; a floor with neither is written as version `1`, byte for byte as above. A version 1 recipe with either, or a version 2 recipe with neither, is refused.

`slope` is `{"at_tail":<length>,"head":[x,y],"tail":[x,y]}` with `"at_head":<length>` or `"slope":<slope>`: the arrow from its tail to its head in grid steps, the top face's height at the tail, and either its height at the head or a rise over a run along the arrow (construct-params' stored slope, `slope:<rise>/<run>`, a fall below zero), every height from the floor's tied height. The top face is the plane through the tail's height rising along the arrow and level across it. It is refused when the tail is the head; when a rise over a run is given along an arrow that is not a whole number of grid steps long; and when it puts any corner of any loop at a height that is not a whole grid step (the edge that starts there is named). Layer thicknesses are plumb: each layer hangs straight down from the sloped top face by its thickness.

```json
{"at_head":"length:q0:-256000","at_tail":"length:q0:0","head":[25600000,0],"tail":[0,0]}
```

`edges` is a list of one or more slab edges, each `{"depth":<length>,"edge":"<edge ID>","foot":<length>,"kind":"thickened","width":<length>}` or `{"depth":<length>,"edge":"<edge ID>","kind":"downturn","width":<length>}`: a profile run below the floor's bottom face along that edge of its boundary (outer loop or hole), flush with its side face, `width` in from the edge at the underside, `depth` below it, a thickened edge tapering to `foot` at its bottom (above zero and at most its width). Where two edges with the same profile meet they are mitred on the corner's bisector; where an edge meets a plain one it ends square. Refused, naming the edge: an edge the boundary lacks, or one edge twice; a width, foot or depth not above zero, a foot wider than the width, a depth beyond 10 m; a piece whose corners fall between grid steps (a width across an edge not along x or y lands only where the edge's length divides it); two different profiles meeting at a corner; a square end at a corner sharper than a right angle; a piece reaching another side of the floor or whose ends cross; two pieces overlapping; a volume that is not a whole number of cubic grid steps. A floor with both a slope and slab edges is refused.

```json
{"depth":"length:q0:1920000","edge":"e0","foot":"length:q0:1280000","kind":"thickened","width":"length:q0:2560000"}
```

## A shape-edited floor

A floor whose top face is shape-edited (job 14.15) is the same record with `op_version` `3` and `top` in its recipe's `args` beside `boundary` and `layers`, and never `slope` or `edges`; a floor whose edits are reset is version `1` again, byte for byte. A version 3 recipe without `top`, with a slope or slab edges, or with a `top` of no point, and a version 1 or 2 recipe with `top`, are refused.

`top` is `{"points":[<point>, ...],"splits":[<split line>, ...]}`, each list in the order the edits were made: a point `{"at":[x,y],"height":<length>,"id":"<ID>"}` (grid steps; its height from the floor's tied height, above zero raised), a split line `{"from":"<point ID>","id":"<ID>","to":"<point ID>"}`. IDs are unique among the points and split lines.

```json
{"points":[{"at":[12800000,9600000],"height":"length:q0:-128000","id":"w"}],"splits":[]}
```

A point on a corner of the boundary sets that corner's height, one on an edge divides it, one inside the floor is a vertex of its own; every corner without a point is at height 0. The top face is the constrained Delaunay triangulation of the corners and points keeping every edge and every split line, each triangle flat through its corners. Refused, naming what: two points or split lines with one ID, two points at one place, a point off the floor or in a hole, a point more than 10 m from the top, a split line naming no point, starting and ending at one point, joining the same two points as another, leaving the floor, running along its edge or crossing another; more than 500 points or 500 split lines; and, with the floor's type, a point lowered so far that the variable layer would be no thickness there.

Layers: with no variable layer every layer follows the top face, its thickness measured square to the triangles over it (piece A113, below); with one, the layers above it do, the layers below it stay flat at their plain depths, and it fills between.

## What a command gives

A command gives a boundary in a plain form, `{"outer":[<corner>, ...],"holes":[[<corner>, ...], ...]}`, each corner `{"id":"<edge ID>","at":[x,y]}` in grid steps, the edge from it to the next; `id` may be left out, for `o<n>` on the outer loop and `h<k>-<n>` on hole `k` (both from 0), and `holes` may be left out. It is written as a new sketch, the outer loop's points and lines first, then each hole's, and stored in the form above.

A sketched outline (job 5.2) adds `"constraints":[<constraint>, ...]` to the plain form: each an object with a `kind` and the numbers of what it relates, corner `k` of the loops in order (outer loop first, then each hole) being point `k` and the edge from it line `k`, lengths in grid steps. The kinds are `coincident` (`a`, `b`: points), `horizontal` and `vertical` (`line`), `parallel`, `perpendicular` and `equal_length` (`a`, `b`: lines), `distance` (`a`, `b`: points, `steps`), `point_line_distance` (`point`, `line`, `steps`, and `side`, `left` or `right`, read from the drawing when left out), `fixed` (`point`) and `point_on_line` (`point`, `line`). The boundary is made from the sketch and these in order, in that order of constraints (a constraint's number is its place in the list, from 0, which `Boundary::with_dimension` and the server's `floor.dimension` name); a kind not listed, a field added, or a point or line the sketch lacks is refused as malformed. The server's commands take the same list with each length as `value`, typed text, in place of `steps`.

The server's commands (`floor.create`, `floor.boundary`: construct-model's FORMAT.md, "Commands") take the same form with each `at` as two typed lengths (`["8 m", "4000"]`), read in the document's units and turned into grid steps before this crate reads it, so a person never types steps. Every boundary they take has an exact area: construct-params' area counts half square steps, so corners that leave half a square step, as corners off whole millimetres often do, are held exactly (piece A103).

## What a builder takes

Before it is built, a floor's recipe is filled from its type (construct-regen's `slabs`): its `args` become exactly `loops` and `layers`. `loops` is the outer loop anticlockwise seen from above, then each hole clockwise, a loop drawn the other way run backwards from its first corner, each corner `{"id":"<edge ID>","at":[x,y]}` in grid steps with the edge from it to the next. `layers` is the type's layers from the top down, each `{"function":"<function>","material":"<material ID>","thickness":<grid steps>}`. A version 2 floor's filled recipe keeps its version and adds `tops` for a slope (the top face's height at each corner of each loop, in the order `loops` lists them, in grid steps) and `edges` for slab edges (each `{"id":"<edge ID>","kind":"<kind>","top":[[x,y,z] x4],"foot":[[x,y,z] x4]}`: its plan at the floor's underside and at its foot, anticlockwise seen from above, along the edge and back along its inner face, in grid steps), and a slope also `depths` (piece A113: each layer face's depth under every point of the top, measured square to the slope, from the top face's `0` to the bottom face's, in grid steps). The builder lifts each layer's bottom face onto the sloped plane at its depth and builds the layer straight up from it to its top face's, and unites the slab edges with the lowest layer. A version 3 floor's filled recipe adds `faces` (each triangle of its top face as `[[x,y,z],[x,y,z],[x,y,z]]` in grid steps, anticlockwise seen from above, `z` from the tied height, each sharing an edge with one before it) and `face_depths` (piece A113: for each triangle in that order, for each of its three corners, the depth under that corner of each layer face that follows the top, `0` first: every face with no variable layer, or the faces down to the variable layer's top), and marks its type's variable layer, if it has one, with `"variable":true` in `layers`; the builder lofts each triangle for each following layer and the variable one between its faces' depths and unites them in order. A filled recipe with `tops` and no `depths`, or `faces` and no `face_depths`, is not filled. How each depth is worked out: a face `T` below the top on a flat floor (the layers above it added up) lies `T sqrt(1 + g^2)` below it, `g` the slope's fall, or on a shape-edited floor `g^2` the mean of the squared falls of the triangles meeting at the corner, each counted by its plan area; worked exactly and rounded once to the nearest grid step, a half up (the note CON-A4-F4-layers-square-to-face); under a corner where the faces over a variable layer, so worked out, would leave it no thickness, they keep their plain depths there. This form is never stored in a record: it is what a builder is handed, and its bytes go into no hash but the built shape's.

## What is worked out and never stored

A floor's area (the shoelace sum over grid steps, holes subtracted, exact: construct-params' area counts half square steps, so corners leaving half a square step are held exactly, piece A103), its perimeter (every edge of every loop, each to the nearest step), its thickness, its volume (per layer, the area by the layer's thickness) and its mass (per layer, from the material's density where the project's materials hold one) are its read-only parameters `floor.area`, `floor.perimeter`, `floor.thickness`, `floor.volume` and `floor.mass` (kilograms), worked from the record each time. Each layer's volume and mass are `floor.layer-<k>.volume` and `floor.layer-<k>.mass` (kilograms), layer `k` counted from 1 at the top, named `Layer <k> (<function>, <material>) volume` and `... mass (kg)`. A mass has no value while the library lacks the layer's material, and the floor's none while any layer's has none. A sloped floor also reads back `floor.top-area` (its top face's area, the plan area times the root of one plus the gradient squared, exactly when that is a whole number of half square steps and otherwise to the nearest square step: exact only where that root is whole in ratio), `floor.highest` and `floor.lowest` (from its tied height: the top face's highest corner, and the bottom face's lowest corner); a floor with slab edges `floor.edge-<edge ID>.length` and `floor.edge-<edge ID>.volume` for each, named `Slab edge <edge ID> (<kind>) length` and `... volume`, and its lowest point is then the deepest foot. `floor.area`, `floor.thickness` and `floor.volume` are the slab's (its thickness the type's), and slab edges are counted apart. A sloped floor's layers are measured square to its slope (piece A113): each holds its plan area times the difference of its two faces' depths (`depths` above), exactly, and its lowest point is the bottom face's depth below the lowest top corner. A shape-edited floor reads back `floor.highest` and `floor.lowest` (its bottom face flat at its plain depth when its type has a variable layer), and each layer following its top holds the sum over its triangles of the plan area times the mean of its three corners' thicknesses (`face_depths` above), its variable layer's volume and mass the same from its flat bottom up, so holding the top's rise; each layer's volume is held exactly when it is a whole number of half cubic steps and otherwise rounded once to the nearest cubic step. The server's parameters view lists them after the parameters a floor's category has, each shown in the document's units, with `from` `read-only`. A flat floor also reads back its four elevations (piece A250): `floor.elevation-top`, `floor.elevation-bottom`, `floor.elevation-top-core` and `floor.elevation-bottom-core`, named `Elevation at Top`, `Elevation at Bottom`, `Elevation at Top Core` and `Elevation at Bottom Core`: its top face's height (its level's elevation and its offset) less the depth of its top face (0), its bottom face and its core's two faces; a sloped or shape-edited floor lists the four without values.

## Ceilings (job A101)

A ceiling type is a type record of category `700` (ceilings) whose system block has the owner tag `ceiling`: `@system.ceiling` holds the same text as a floor type's layers (above), from the ceiling's upper face down, so the last layer is the exposed finish.

A ceiling is an element record of the ceilings category, kind `ceiling`, recipe `construct/ceiling` op version 1: a floor's record (above) with the boundary in `boundary`, `{"type":"layers"}` in `layers`, and optionally a grid in `grid`, compact JSON in the same sense as the rest, whole numbers only:

```json
{"angle":0,"depth":7680000,"origin":[0,0],"width":3840000}
```

`width` and `depth` are a tile's size along the pattern's x and y axes in grid steps (each above 0 and at most 100 m), `origin` a point a grid line goes through in grid steps, `angle` whole degrees from 0 up to 180. The reader refuses any other field, any value that is not a whole number and any value out of those ranges; a ceiling's recipe of version 2 is refused (it never slopes by an arrow nor has slab edges). Its tie is its exposed face (construct-model's FORMAT.md, "Ceilings"). Filled for a builder it is a floor's filled recipe (above) and drops `grid`. What it reads back (`ceiling.area`, `ceiling.perimeter`, `ceiling.thickness`, `ceiling.volume`, `ceiling.mass`, and for a grid at 0 or 90 degrees `ceiling.tiles` and `ceiling.tiles-cut`) is worked out and never stored.

**A shape-edited ceiling** (piece A121, [the shape note](../../notes/CON-A4-F4-floor-shape-editing.md)): a ceiling whose top face is shape-edited is the same record with `op_version` `3` and `top` in its recipe's `args` beside `boundary`, `layers` and, if it has one, `grid`; `top` is a floor's (above, "A shape-edited floor"), read and refused by the same rules, and a ceiling whose edits are reset is version `1` again, byte for byte, its grid kept. A version 3 ceiling without `top`, or with a `top` of no point, and a version 1 ceiling with `top`, are refused. A point's height is how far the ceiling is raised (above zero) or lowered there from where its tie puts it: the tie is the exposed face, and every layer follows the top (a ceiling type has no variable layer), so the exposed face moves with the top. Its filled recipe is a shape-edited floor's (`faces` and `face_depths`, `z` from the top face as its tie puts it, the layers hanging below) and drops `grid`; its tiles are counted in plan. A shape-edited ceiling also reads back `ceiling.highest` and `ceiling.lowest`, the exposed face's highest and lowest points from where its tie puts it: each triangle's corner height plus the type's total thickness less the depth of the last layer face under that corner (measured square to the top).

## Later versions

Arc edges are held already and refused; allowing them takes a check away and changes no byte. Constraints in the sketch were held and refused in the first version and are now solved, which changed no byte. A core in a floor type, and slab edges under a sloped floor, will be new versions here, read beside versions 1 and 2 for ever.
