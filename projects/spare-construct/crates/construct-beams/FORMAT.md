# Beam types and beams, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [element types format](../construct-types/FORMAT.md) whose system block a beam type fills, the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a beam uses unchanged, the [levels format](../construct-levels/FORMAT.md) whose tie a beam carries, the [grids format](../construct-grids/FORMAT.md) whose grid lines a beam's ends may stand on, the [profiles format](../construct-profiles/FORMAT.md) whose profiles a beam type may name, and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/stored.rs`](src/stored.rs), [`src/section.rs`](src/section.rs), [`src/beam_type.rs`](src/beam_type.rs) and [`src/beam.rs`](src/beam.rs) are the reader library; the decisions behind it are in [the beams note](../../notes/CON-A5-F1-P2-beams.md).

## A beam type

A beam type is an element type of the beams category (`1200`) whose system block has the owner tag `beam` and one line of compact JSON in one spelling:

```json
{"version":1,"section":{"shape":"rectangle","width":"length:q0:1920000","depth":"length:q0:3840000"},"material":"concrete-regular"}
```

| Field | Holds |
| --- | --- |
| `version` | `1` |
| `section` | `{"shape":"rectangle","width":<length>,"depth":<length>}`, each length stored text (`length:q0:<steps>`), `width` across the beam and `depth` up; or `{"shape":"profile","profile":<ID>}`, one of the document's profiles, its `u` across the beam and its `v` up |
| `material` | A construct-materials ID |

A rectangle's sizes are checked as construct-profiles checks a rectangle's (above zero, whole grid steps, within its largest size). A profile is named by ID only: the type holds no copy of it, and a beam of the type is built from the profile as the document holds it when it is built. The fields are in the order shown and nothing else is allowed; a reader refuses another spelling of the same data, a version it does not read, and a size the rules refuse. Three types of our own are offered (`beam.defaults`): `beam-concrete-300x600`, `beam-concrete-400x800` and `beam-timber-90x290`.

## A beam

| Field | On a beam record |
| --- | --- |
| `id`, `document` | The beam's permanent ID, and its document |
| `kind` | `beam` |
| `name` | The name people see; the ID unless given |
| `level`, `placement`, `references` | `0`, `{"x":0,"y":0,"z":0}`, `[]`: the ends are in the recipe, in exact steps |
| `props` | `@category`: `1200`; `@type`: its beam type's ID; `@level` and `@level.offset`: its level and the start's height above it (construct-levels' tie); `released_from`, only when an end was let go of a grid line that was deleted: that line's name as a person reads it (`grid A`) |
| `recipe` | `owner` `construct`, `schema` 1, `op` `beam`, `op_version` 1, and the arguments below |

| Argument | Holds |
| --- | --- |
| `start`, `end` | `{"point":[<length>,<length>]}`, or `{"grids":[<grid ID>,<grid ID>],"cross":<n>}`: where the two grid lines cross, `cross` counting their crossings from 0 in order of x then y |
| `rise` | How far the end's top stands above the start's, a stored length (below for less than zero) |
| `section` | `{"type":"section"}`: the section is read from the beam's type when it is built |

```json
{"id":"B-1","document":"DOC-1","kind":"beam","name":"B-1","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"beam","op_version":1,"args":{"end":{"grids":["G-2","G-A"],"cross":0},"rise":"length:q0:0","section":{"type":"section"},"start":{"grids":["G-1","G-A"],"cross":0}}},"props":{"@category":"1200","@level":"L-1","@level.offset":"length:q0:0","@type":"beam-concrete-300x600"},"references":[]}
```

A beam's top runs along its line: the start's top stands at its level's elevation plus its offset (construct-levels' one function, `height_of`), and the end's top `rise` above that. An end on two grid lines stands where they cross as the document stands, so it follows them when they move; two grids that do not cross, or cross fewer times than `cross`, and a grid that is gone fail the build as `BadGrid`. A grid line deleted under a beam lets go of the beam's ends on it: each keeps its place as a point, and `released_from` says which line it was. A beam has some run in plan (`NoRun` otherwise), is at most 100 m end to end and at most 60 degrees steep (its rise squared at most three times its run in plan squared), `BadSize` otherwise.

## The line the builders take

What is built is derived, never stored. The filled recipe holds `line` (the start and the end once cut back, `[[x,y,z],[x,y,z]]` in grid steps, z above the start's top), `section` (the type's section as the type holds it), construct-profiles' `profiles` (the text of the profile the section names, when it names one), `material`, and, for the regenerator's reads, `grids` (the grid lines its ends stand on and those the members its ends meet stand on) and `meets` (the IDs of what its ends were cut back at).

The section stands plumb in the upright plane through the line's start, square to the line in plan: the line runs along the top middle of the section's box, `u` across toward the left of the run and `v` down from the line. On a slope each `v` is stretched by the slope (the line's length over its run in plan, rounded once to the step), so the section square to the beam is the type's and the ends are plumb. The section is swept along the line, so every corner at the end is a corner at the start moved by the same whole steps. Along the grid's x or y axis every corner is exact; at another angle in plan each place across is rounded once to the nearest step, halves away from zero, decided in whole numbers, and a section is taken only where it stands at two places across at most (a rectangle's two sides): any other is refused as `NotFlat`.

An end meets a member (a column's ring, or another beam's footprint in plan, with how high it stands) when the end's point in plan is inside the member's outline or on it and the beam's section at that end shares some height with it. A beam meets another beam only where it frames into it: when neither of the other's own ends is inside this beam's footprint or on it, so two beams that end at one point (a corner, or one running on from the other) run to that point as drawn. A met end is cut back square to its line to the nearest place along it where its band in plan (the strip between its two sides) is clear of every outline it meets, worked out in exact fractions and rounded once to the step, halves away from zero. A beam cut back from both ends until nothing is left fails as `CutToNothing`, naming what each end meets.

## What a beam reads back

Worked out each time, never stored, as read-only parameters under fixed IDs: `beam.length` ("Cut length", its line end to end once cut back, rounded once to the step), `beam.area` ("Section area", the section's area), `beam.volume` (the area times the cut length, exact) and `beam.mass` ("Mass (kg)", kilograms to three places, from the type's material in construct-materials' library; none when the library lacks it).

## Rules a reader checks

Reading refuses what writing would not give, so one beam has one byte string: a record of another kind; a level, placement or reference; a recipe of another owner, schema, version or operation; arguments other than exactly the four above; an end that is neither a point of two stored lengths nor two grid IDs and a whole crossing number; a rise that is not a stored length in its one spelling.
