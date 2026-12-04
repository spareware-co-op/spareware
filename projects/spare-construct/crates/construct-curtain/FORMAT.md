# Curtain walls, version 1 (a grid turned in a face, version 2; mullions made from profiles, version 3)

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [element types format](../construct-types/FORMAT.md) whose system block it fills, the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses, and [construct-model's FORMAT.md](../construct-model/FORMAT.md) ("Curtain walls") for the element record. **We may stop writing an old version. We never stop reading it.** [`src/stored.rs`](src/stored.rs), [`src/edits.rs`](src/edits.rs) and [`src/record.rs`](src/record.rs) are the reader library; the decisions behind it are in [the curtain walls note](../../notes/CON-A4-F6-P1-curtain-walls.md), and those on profiles in [note CON-A4-F6-P1](../../notes/CON-A4-F6-P1-member-profiles.md).

Every length below is in construct-params' stored spelling, `length:q0:<steps>` (steps of the length grid, 6,400 to the millimetre; `length:q0:9600000` is 1.5 m).

## A curtain wall type

A type record of category `200` (curtain walls) whose system block has the owner tag `curtain`: the `props` key `@system.curtain` holds this text, compact JSON, no spaces, the fields in exactly this order:

| Field | Value |
| --- | --- |
| `version` | `1` |
| `vertical` | The layout of the lines that run up the wall, standing at distances along it from its start: as below |
| `horizontal` | The layout of the lines that run along the wall, standing at heights above its base |
| `panel` | What each cell holds unless a wall swaps it: a panel, as below |
| `mullions` | `{"interior-vertical":p,"interior-horizontal":p,"border-vertical":p,"border-horizontal":p}`, each a profile as below or `null` for none |
| `crossing` | `vertical` or `horizontal`: which mullion runs through where two cross |

A layout is one of `{"layout":"none"}`; `{"layout":"spacing","spacing":<length>,"justify":"start"|"centre"|"end"}`; `{"layout":"count","count":<1 to 1000>}`; `{"layout":"most","spacing":<length>}` (the fewest equal panels none wider). A spacing is above 0.01 mm.

A panel is one of `{"kind":"glazed","thickness":<length>,"offset":<length>,"material":<id>}`, the same with `"kind":"solid"`, `{"kind":"empty"}`, or `{"kind":"door","family":"sha256:<64 hex>","type":<key>}` (a family recipe of the library by its content id and one of its types by its key). A thickness is above 0, at most 2 m, and an even number of steps (it is centred on its offset); an offset is at most 2 m either way, positive toward the exterior.

A profile is `{"shape":"rectangle","width":<length>,"depth":<length>,"offset":<length>,"material":<id>}`: its width along the face it stands on, its depth across the wall, both above 0, at most 2 m and an even number of steps; its offset as a panel's. From version 3 a profile may instead be made from one of the document's profiles: `{"shape":"profile","profile":<id>,"offset":<length>,"material":<id>}`, its width and depth then that profile's box ([construct-profiles' format](../construct-profiles/FORMAT.md)), its offset where the box's middle stands.

**Version 2: a grid turned in a face** (CON-A4-F6-P2). A sloped glazing type's grid may be turned in each face it is laid on: then the text is version 1's with `"version":2` and one more field after `crossing`, `"angle":"angle:<units>"` (construct-params' stored angle, 9,000,000 units to the degree), the turn from the face's own along toward its up, under a right angle either way and not zero. A grid that is not turned is written as version 1, so every type written before is the same bytes; version 1 holds no `angle` and version 2 always one. A curtain wall type's grid is never turned (a curtain wall's grid runs along and up it).

**Version 3: mullions made from the document's profiles** (job 14.1c, note CON-A4-F6-P1). A type with at least one mullion slot made from a profile is written as version 1's or version 2's text with `"version":3`, holding `angle` exactly when its grid is turned. A type whose mullions are all rectangles is written as version 1 or 2, so every type written before is the same bytes; version 3 always names a profile. A corner profile (construct-profiles' `corner-` shapes) stands only in the `border-vertical` slot, where a curtain wall ends, mirrored at its start; a type naming one in another slot is refused. Sloped glazing and a face's curtain system take rectangles only for now, and refuse a type of version 3.

```json
{"version":1,"vertical":{"layout":"spacing","spacing":"length:q0:9600000","justify":"centre"},"horizontal":{"layout":"spacing","spacing":"length:q0:6400000","justify":"start"},"panel":{"kind":"glazed","thickness":"length:q0:153600","offset":"length:q0:0","material":"glass-plate"},"mullions":{"interior-vertical":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000","offset":"length:q0:0","material":"timber-douglas-fir"},"interior-horizontal":null,"border-vertical":null,"border-horizontal":null},"crossing":"vertical"}
```

## A sloped glazing type

A type record of category `600` (roofs) whose system block has the same owner tag, `curtain`, and the same text as above: a roof of such a type is sloped glazing, each face of its bottom face carrying the grid ([`src/face.rs`](src/face.rs); construct-roofs' format, "What a builder takes"). Its panel is glazed, solid or empty, never a door.

## A curtain system on a face

A curtain wall record (construct-model's FORMAT.md, "Curtain walls") whose recipe holds `"system":"face"` in place of `start`, `end` or `length`, and of `height`: it covers the face of the layered wall it is hosted on, and is laid out as a curtain wall on that face's line, its height its host's.

## A curtain wall's own edits

The recipe argument `grid` of a curtain wall (construct-model's FORMAT.md, "Curtain walls"), left out when it has none. A JSON object with exactly these fields:

| Field | Value |
| --- | --- |
| `added` | `{"vertical":[<length>...],"horizontal":[<length>...]}`: grid lines the wall adds, each by where it stands |
| `removed` | The same: lines its type lays out that the wall removes |
| `omitted` | `[{"line":"vertical"|"horizontal","at":<length>,"from":<length>}...]`: segments it leaves out, each by its line and the crossing it starts at (`0` for the first) |
| `panels` | `[{"at":[<along>,<up>],"panel":<panel>}...]`: panels it swaps, each by the corner its cell starts at |

Every list is in order (lengths ascending; segments by line direction, vertical first, then place, then start; panels by along, then up) without repeats.

## Rules a reader checks

A text that breaks one is refused, never repaired: it is the JSON above with no other field, spacing or order; the version is one this reader knows, and the lowest that holds what the text says (a turn only from version 2, a profile only from version 3); every length is in its one spelling; every value passes its check (a spacing, a count, a size, a door's family and type); a grid with no edits is no argument, not an empty object; lists are in order without repeats. Writing what was read gives the same bytes.

## What is not stored

Where each line, panel and mullion stands, every solid (a mullion made from a profile is that profile's outline swept along it, its box where a rectangle's would be; a panel, or a mullion stopped at it, ends at its material: the plane across the part through the outline's point nearest the part within the part's own depth, to the grid step on the part's side, and a mullion running through with nothing after it on its line ends where the panel beyond does), the profiles a type names (handed to each wall's recipe as it is built: construct-profiles' format, "A member's recipe"), the quantities (length, height, area, panels and their area, glazed area, mullions and their length) and which edits have no place in the grid (a removed line its type no longer lays out, a segment of a line that is gone, a swap of a panel that has merged) are worked out from the text each time and never stored.

## Later versions

A grid line's own offset, one corner mullion shared by two curtain walls that meet, profiles on a face's grid, and curved curtain walls will be new versions here, read beside versions 1, 2 and 3 for ever.
