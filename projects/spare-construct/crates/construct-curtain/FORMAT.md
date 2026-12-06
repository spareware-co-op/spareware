# Curtain walls, version 1 (a grid turned in a face, version 2; mullions made from profiles, version 3; each border on its own, version 4)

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
| `mullions` | `{"interior-vertical":p,"interior-horizontal":p,"border-vertical":p,"border-horizontal":p}`, each a profile as below or `null` for none: `border-vertical` stands at both ends (a face's verges), `border-horizontal` at the foot and the head (a face's other edges); from version 4 each border may be its own |
| `crossing` | `vertical` or `horizontal`: which mullion runs through where two cross |

A layout is one of `{"layout":"none"}`; `{"layout":"spacing","spacing":<length>,"justify":"start"|"centre"|"end"}`; `{"layout":"count","count":<1 to 1000>}`; `{"layout":"most","spacing":<length>}` (the fewest equal panels none wider). A spacing is above 0.01 mm.

A panel is one of `{"kind":"glazed","thickness":<length>,"offset":<length>,"material":<id>}`, the same with `"kind":"solid"`, `{"kind":"empty"}`, or `{"kind":"door","family":"sha256:<64 hex>","type":<key>}` (a family recipe of the library by its content id and one of its types by its key). A thickness is above 0, at most 2 m, and an even number of steps (it is centred on its offset); an offset is at most 2 m either way, positive toward the exterior.

A profile is `{"shape":"rectangle","width":<length>,"depth":<length>,"offset":<length>,"material":<id>}`: its width along the face it stands on, its depth across the wall, both above 0, at most 2 m and an even number of steps; its offset as a panel's. From version 3 a profile may instead be made from one of the document's profiles: `{"shape":"profile","profile":<id>,"offset":<length>,"material":<id>}`, its width and depth then that profile's box ([construct-profiles' format](../construct-profiles/FORMAT.md)), its offset where the box's middle stands.

**Version 2: a grid turned in a face** (CON-A4-F6-P2). A sloped glazing type's grid may be turned in each face it is laid on: then the text is version 1's with `"version":2` and one more field after `crossing`, `"angle":"angle:<units>"` (construct-params' stored angle, 9,000,000 units to the degree), the turn from the face's own along toward its up, under a right angle either way and not zero. A grid that is not turned is written as version 1, so every type written before is the same bytes; version 1 holds no `angle` and version 2 always one. A curtain wall type's grid is never turned (a curtain wall's grid runs along and up it).

**Version 3: mullions made from the document's profiles** (job 14.1c, note CON-A4-F6-P1). A type with at least one mullion slot made from a profile is written as version 1's or version 2's text with `"version":3`, holding `angle` exactly when its grid is turned. A type whose mullions are all rectangles is written as version 1 or 2, so every type written before is the same bytes; version 3 always names a profile. A corner profile (construct-profiles' `corner-` shapes) stands only in the `border-vertical` slot, where a curtain wall ends, mirrored at its start; a type naming one in another slot is refused. Sloped glazing and a face's curtain system take rectangles only for now, and refuse a type of version 3.

**Version 4: each border on its own** (job 14.1d, piece A145). A type whose two ends' mullions differ, or whose foot's and head's do, is written as version 3's text with `"version":4` and `mullions` naming each border on its own: `{"interior-vertical":p,"interior-horizontal":p,"border-start":p,"border-end":p,"border-foot":p,"border-head":p}`, holding `angle` exactly when its grid is turned and naming profiles or not. A curtain wall's start is its left end seen from outside (its exterior is on the right walking from its start to its end) and its end its right; its foot is its base and its head its top. On a face (sloped glazing), a verge at the face's low end along its eaves takes the start's mullion and one at its high end the end's (the outline, anticlockwise seen from outside, runs down the first and up the second), an edge the outline runs the positive way along (its eaves) the foot's, and any other edge (a ridge, a hip) the head's. A type whose borders are alike each way is written as version 1, 2 or 3, each pair once, so every type written before is the same bytes; version 4 always has a pair that differs.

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

## Corners

Where two free curtain walls (each with its own line of some length: not embedded, not a curtain system) end at one point, one corner member stands there, built by one of them ([`src/corner.rs`](src/corner.rs); note CON-A4-F6-P1-member-profiles, "Corners"). The rule, fixed:

- **Where.** A corner member stands only where exactly two curtain walls end at the point, square to each other (the dot product of their lines' directions exactly zero), standing at the same base and of the same height. Two walls in a straight line, their bodies either side of the point on one line (a split facade), make no corner: each keeps its own border, clear of the other's, and nothing is written. Otherwise each keeps its own border mullion and the corner is refused in words, listed with the edits that have no place in the grid.
- **The owner.** The member is a vertical border mullion, so it stands only where at least one of the two walls' types has one at the end that meets (its start's or its end's border). Where neither has, there is no member: each runs its parts to its own end, so the two overlap on the inside of the turn at any angle, and the meeting is refused in words saying so. Where one has, that wall owns the corner. Where both have, the wall whose end meets the other's start owns it; where both end there, or both start there, the wall whose ID is lower (compared as text) owns it.
- **The member.** It is the owner's border mullion profile at that end, the owner builds it the whole height, and the other wall leaves its own border mullion at that end out. In the owner's frame its box lies across where the owner's border mullion would (its offset and depth), and along from the far face of the other wall's band (as the owner's offset and depth put it on the other wall) back by the profile's width: a 100 by 100 mm corner profile on the line of two walls fills the square their bands share. A corner profile is turned to the corner, mirrored along at the owner's start and across where the other wall runs toward the owner's exterior, so its outside corner is the corner's outside; any other profile stands as it is drawn.
- **Closing it.** The member must reach both walls' outer faces: it is at least as wide as both bands are deep (its own depth). One narrower (the 50 by 150 mm border of the default 1.5 m by 1 m type) would leave the corner open at the sill and head, so both walls are refused in words saying the owner's type needs a corner mullion at least as deep as both bands.
- **Meeting it.** Each wall's panels and mullions that end at the corner end at the nearer of the member's material (as at any mullion, within the member's box across) and the mitre, the line through the member's box from the inside corner of the two walls' bands to the outside corner, taken at the part's own faces, each end to the grid step on the part's side. A part that is not a slab (a door or an empty panel) ends at the nearer of the member's box and the mitre's ends. The two walls' parts lie on either side of the mitre, so none overlaps another or the member. A part with no room between the member and the grid line next to it is refused in words naming the corner and the line, and so is a mullion whose profile overlaps the member's (the clearance below).
- **Deeper parts.** A part that does not end at the corner, or one deeper than the member (a sill or head deeper than it, a deep mullion beside the corner), can still reach past the mitre into the other wall's parts. So each wall is laid out with this corner alone (what stands at either's other end is that end's to say), and every solid of the one is asked exactly against every solid of the other: each a profile's outline or a box swept along its run, compared in fractions of the grid's steps, two that only touch sharing no room. Where two share some room, the first of the wall's solids in its grid's order and the first of the other's it meets are written into the corner, and the wall is refused in words naming the corner and the two parts (a sill 300 mm deep against a member 150 mm square reaches 150 mm inside, into a fin of the other wall 150 mm from the corner).

**Clearance.** Wherever a panel or a crossing mullion ends at a mullion's material, two mullions side by side can stand nearer than their boxes: no two neighbouring mullions' outlines (a rectangle's box, a profile's outline, a corner member's) may overlap where they stand over the same run, each pair compared exactly on the length grid, and a wall where two do is refused in words naming both grid lines (tees 60 mm wide on lines 40 mm apart), or the corner and the line beside it.

Each wall's corners are written into its recipe as the argument `corners`, worked out from the walls that meet it each time it is built and never stored. A JSON object with the fields `start` and `end` (each only where that end has a corner) and `refused` (only where a corner is refused):

| Field | Value |
| --- | --- |
| `start`, `end` | `{"with":<id>,"at":"start"\|"end","toward":"exterior"\|"interior","owner":true\|false,"member":<profile>,"overlap":{"part":<part>,"other":<part>}}`: the other wall, which of its ends meets this one, which side of this wall it runs to, whether this wall builds the member, the member's profile as a type's text holds one, and (only where they share some room) this wall's part and the other's, each `"member"`, `{"panel":{"at":[<length>,<length>]}}` (the corner its first cell starts at) or `{"mullion":{"line":"vertical"\|"horizontal","at":<length>,"from":<length>}}` (its line and the crossing its segment starts at), each length in its stored spelling |
| `refused` | `[<text>...]`: each corner refused, in words |

A member made from one of the document's profiles has that profile's text copied into the other wall's `profiles` argument from the owner's, so each wall reads it in itself (construct-profiles' format, "A member's recipe"). A reader refuses a `corners` it cannot read, and a member whose profile it was not handed.

```json
{"end":{"with":"CW-B","at":"start","toward":"interior","owner":true,"member":{"shape":"profile","profile":"corner-100","offset":"length:q0:0","material":"timber-douglas-fir"}}}
```

## Rules a reader checks

A text that breaks one is refused, never repaired: it is the JSON above with no other field, spacing or order; the version is one this reader knows, and the lowest that holds what the text says (a turn only from version 2, a profile only from version 3, borders on their own only in version 4 and pairs only before it); every length is in its one spelling; every value passes its check (a spacing, a count, a size, a door's family and type); a grid with no edits is no argument, not an empty object; lists are in order without repeats. Writing what was read gives the same bytes.

## What is not stored

Where each line, panel and mullion stands, every solid (a mullion made from a profile is that profile's outline swept along it, its box where a rectangle's would be; a panel, or a mullion stopped at it, ends at its material: the plane across the part through the outline's point nearest the part within the part's own depth, to the grid step on the part's side, and a mullion running through with nothing after it on its line ends where the panel beyond does), the profiles a type names (handed to each wall's recipe as it is built: construct-profiles' format, "A member's recipe"), the quantities (length, height, area, panels and their area, glazed area, mullions and their length) and which edits have no place in the grid (a removed line its type no longer lays out, a segment of a line that is gone, a swap of a panel that has merged) and the corners (above) are worked out from the text each time and never stored.

## Later versions

A grid line's own offset, profiles on a face's grid, and curved curtain walls will be new versions here, read beside versions 1, 2, 3 and 4 for ever. A corner member where curtain walls meet at another angle, or where three meet, needs no new text (corners are never stored): it is the corner rule's to grow.
