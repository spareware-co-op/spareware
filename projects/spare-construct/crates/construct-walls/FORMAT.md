# Wall types, versions 1 and 2

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [element types format](../construct-types/FORMAT.md) whose system block it fills and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/stored.rs`](src/stored.rs) and [`src/wall_type.rs`](src/wall_type.rs) are the reader library; the decisions behind it are in [the wall layers note](../../notes/CON-A4-F2-P1-wall-layers.md).

## Where it sits

A wall type is a type record of category `100` (walls) whose system block has the owner tag `wall`: the `props` key `@system.wall` holds the text below, and construct-types stores it untouched. Its `@params` lists `wall.flipped` and `wall.location-line`, the two parameters each wall instance holds.

## The text

Compact JSON, no spaces, the fields in exactly this order:

| Field | Value |
| --- | --- |
| `version` | `1` for a type that wraps nothing, `2` for one that wraps (job 6.1) |
| `core` | `{"exterior":e,"interior":i}`: each a count of layers on that boundary's exterior side, `0 <= e < i <= n` |
| `wrap` | Version 2 only: `{"ends":<ends>,"inserts":<inserts>}`, the type's wrapping at free ends (`none`, `exterior`, `interior`) and at inserts (`none`, `exterior`, `interior`, `both`), not both `none` |
| `layers` | The layers in order from the exterior face (first) to the interior face (last), each as below |
| `vertical` | Only where it says something (job 28.35): `{"sample":<length>,"cutoff":<length>,"regions":[...]}`, its Sample Height only where it is not 6000 mm, its cut-off height only where it is not half its Sample Height, and its regions only where its layers change up its height, as in "Vertical structure" below |

| Layer field | Value |
| --- | --- |
| `function` | `structure`, `substrate`, `thermal` (insulation or an air space), `finish` or `membrane` |
| `thickness` | A length in construct-params' stored spelling, `length:q0:<steps>` (steps of the length grid, 6,400 to the millimetre; `length:q0:80000` is 12.5 mm): never below 0, and 0 only for a membrane |
| `material` | The material's permanent ID ([construct-materials](../construct-materials/src/material.rs)) |
| `wraps` | `true` or `false`: whether it wraps where the type (or a wall's own choice) wraps its side, at free ends and at inserts |
| `priority` | Only where it is not its function's: its own priority at joins, `1` to `5`, or `0` for none (the other program's Priority column) |
| `structural` | Only when `true`: its material is the type's structural material; one core layer at most |
| `variable` | Only when `true`: its thickness may vary along the wall; one layer at most, never 0 thick |
| `extends` | Only where it extends: `top`, `bottom` or `both`, the edges at which it runs past the wall's top or base by the wall's Top and Base Extension Distance (the other program's unlocked region edges); never for a layer 0 thick |

```json
{"version":2,"core":{"exterior":1,"interior":2},"wrap":{"ends":"exterior","inserts":"both"},"layers":[{"function":"finish","thickness":"length:q0:80000","material":"plasterboard-gypsum","wraps":true},{"function":"structure","thickness":"length:q0:576000","material":"timber-douglas-fir","wraps":false},{"function":"finish","thickness":"length:q0:80000","material":"plasterboard-gypsum","wraps":true}]}
```

## Rules a reader checks

A text that breaks one is refused, never repaired: it is the JSON above with no other field, spacing or order; the version is one this reader knows (1 or 2); version 1 has no `wrap` and version 2 has one that wraps something; at least one layer; every thickness a length in its one spelling, not below 0, and 0 only for a membrane; the layers add up to at most 10 m; both boundaries within the layers and the exterior before the interior; at least one core layer thicker than 0; no core layer wraps. Writing what was read gives the same bytes.

## What is not stored

Total thickness, face depths, location lines and offsets are worked from the text each time and never stored. An instance's location line and side are its own parameter values (`choice:<key>` with the keys `wall-centre`, `core-centre`, `exterior-finish-face`, `interior-finish-face`, `exterior-core-face`, `interior-core-face`, and `yesno:yes` or `yesno:no`).

## Wrapping

What the wrapping does is note [CON-A4-F2-P4-wall-wrapping](../../notes/CON-A4-F2-P4-wall-wrapping.md) and [`src/wrap.rs`](src/wrap.rs): a layer whose flag says it wraps turns the corner at a free end, or into a door's or window's opening, on the side the type's wrapping names there, and runs across the wall: at a free end to the far side's outermost layer as strong as it, at an insert to the wall's centre or the insert's closure plane. A wall may choose its own wrapping over its type's (its record's `wrapping`, construct-model's FORMAT.md, "Walls").

## Vertical structure

A type whose layers change up the wall's height (job 28.35, piece A260, [`src/vertical.rs`](src/vertical.rs)) stores its section cut into regions, each a rectangle owned by one layer, as the other program's Edit Assembly makes them with Split Region, Merge Regions and Assign Layers:

```
"vertical":{"regions":[{"layer":1,"across":["length:q0:128000","length:q0:1504000"],"up":[{"base":"length:q0:0"},{"base":"length:q0:6400000"}]},...]}
```

- `layer`: the owning layer's index from the exterior face.
- `across`: its two depths from the exterior face, the nearer first.
- `up`: its bottom and its top, each `{"base":<length>}` (up from the wall's base) or `{"top":<length>}` (down from the wall's top). A boundary drawn below the cut-off height is kept from the base and one at it or above from the top, so a wall of any height takes the same bands; a wall no taller than the farthest rise from its base and the farthest from its top added is refused in the other program's words.

The cut-off height (`cutoff`) is the other program's: half the Sample Height on a new type and after its layers are set anew (down to the length grid's step where the half falls between two); after the Sample Height changes, the lowest boundary that moved with the top (the lowest kept from the top, or the top itself). It lies from 0 to the Sample Height, above every boundary kept from the base and at or below every boundary kept from the top, drawn at the Sample Height; the Sample Height is above the least a wall of the type may be.
- `extends`: only where it extends, `top`, `bottom` or `both`, at an edge of the wall it touches (a type with regions extends by its regions, its layers never).

The regions are in one order (by layer, then up, then across) and a reader refuses, never repairs: regions that do not tile the section once and wholly; a region of a membrane or of a layer the type lacks; a region owned by a layer on its interior side; owners out of order from the exterior face to the interior at any height; a layer with no region; a layer never exactly its own thickness at any height; the plain type's regions written out (each layer its own thickness from base to top: that is the plain type, stored with no `vertical`); a Sample Height of 6000 mm written; a cut-off height of half the Sample Height written, or one that does not sort the boundaries; a Sample Height no taller than the least a wall of the type may be; an empty `vertical`.

## Stacked wall types

A stacked wall type (piece A127, [note CON-A4-F2-P3-stacked-walls](../../notes/CON-A4-F2-P3-stacked-walls.md), [`src/stack.rs`](src/stack.rs)) is wall types one above another in one wall. It is a type record of category `100` whose system block has the owner tag `stack`: `@system.stack` holds compact JSON, no spaces, the fields in exactly this order:

```
{"version":1,"align":"exterior-finish-face","parts":[{"type":"wall-concrete-200","height":"length:q0:5760000","offset":"length:q0:0"},{"type":"wall-partition-stud-90","height":"rest","offset":"length:q0:0"}]}
```

- `version`: 1.
- `align`: the location line every part lays on the wall's reference line (the keys above), so parts of different thicknesses stand flush on that line.
- `parts`, from the base up, at least 2 and at most 16: each part's wall type by its permanent ID (a type of this format with layers, never another stacked type), its `height` (a length in its one spelling, above 0, or `rest`: exactly one part takes the rest of the wall's height) and its `offset` across the wall (a length, positive toward the exterior, at most 10 m either way).

A reader refuses, never repairs: any other field, spacing or order; a version it does not know; fewer than 2 parts or more than 16; no rest part or two; a fixed height not above 0; the fixed heights adding up to more than 1 km; an offset beyond 10 m. Its `@params` lists `wall.flipped` and `wall.location-line` as any wall type's; a stacked wall reads only `wall.flipped`, its type's `align` being its line. Each part's band of a wall's height, its layers' faces and its location lines are worked from the text each time ([`Stack::bands`](src/stack.rs), [`Stack::part_offsets`](src/stack.rs)) and never stored; a wall no taller than its fixed parts is refused, never squeezed.

## Later versions

A per-layer field added since version 2 (`priority`, `structural`, `variable`, `extends`), and the type's `vertical`, are left out while they say nothing, so every text written before it reads, and writes back, the same bytes. Anything a later job stores that an older text cannot leave out will be a new version here, read beside versions 1 and 2 for ever.
