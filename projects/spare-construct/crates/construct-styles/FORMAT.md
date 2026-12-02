# Fill patterns: the stored form, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3. **We may stop writing an old version. We never stop reading it.** The reader is this crate (`FillPatternTable::from_bytes`); it writes what it read again and refuses the data if the bytes differ, so a table has one spelling. The same data is always the same bytes.

A fill pattern is what an area is filled with. It is made of **line families** and is one of two kinds:

- **drafting**: fixed to the paper. Every length is a printed length in whole **micrometres**, the same size on the sheet at every view scale. For cut faces and filled regions. A drafting pattern with no family is the **solid fill**: the whole area in one colour.
- **model**: fixed to the model. Every length is a real length in whole **grid steps** of the geometry kernel (6,400 to the millimetre, construct-params' `Length`), laid on the face it covers, moving and turning with the element. For surfaces, such as brick courses and tiles. A model pattern has at least one family.

## A pattern

```json
{"id":101,"name":"brick running","pen":1,"model":[ ...families... ]}
```

`id` is the permanent number (the standard set's are 1 to 999, a project's own start at 1,000, and one is never given out twice). `name` is what people see and what a material's fill, a filled region and a view's rule name the pattern by (1 to 64 characters, no control character or outer space; unique across the standard set and the project's own). `pen` is the model pen, by number, its lines print with. The families are under the key `drafting` or `model`, exactly one of them.

## A line family

```json
{"direction":[1,0],"origin":[0,0],"shift":0,"offset":480000,"marks":[]}
```

- `direction`: the angle of the lines, held **exactly** as a whole vector, in lowest terms, never zero, running to the right (`x` above 0) or straight up (`[0,1]`). 0 degrees is `[1,0]`, 45 is `[1,1]`, 90 is `[0,1]`, 135 is `[1,-1]`; any angle whose tangent is a ratio of whole numbers is `[run,rise]`. Each part is at most 1,000,000 in size. An angle that is not such a ratio is not held, because nothing could lay it exactly.
- The family's **run axis** is x (y for `[0,1]`) and its **cross axis** is the other. Line number `k` (any whole number) passes through `origin + k (shift along the run axis, offset along the cross axis)` with the family's direction. So `offset` is the distance from one line to the next across the lines, and `shift` is how far each line's start moves along from the line before (a running bond). Every length is measured along an axis, never along a slanted line, so every point is an exact fraction: for a 45 degree family a length `l` is `l` along x and `l` times the square root of two along the line.
- `origin`: a point line 0 passes through, `[x, y]`. `shift` and `offset` may be negative; the lines must not lie on one another (`offset` and `shift` give a spacing above zero across the lines).
- `marks`: one cycle of dashes, gaps and dots along each line, from that line's start, repeated both ways, its lengths measured along the run axis too. Each mark is a whole number: above zero a dash of that length, below zero a gap, zero a dot (a mark as wide as the line and of no length). At most 32; no marks is a continuous line; a cycle must have a dash or a dot and a length above zero.
- Lengths are in the pattern kind's unit and may not pass one metre either way (drafting) or one kilometre (model). A pattern has at most 16 families.

## The standard set

One JSON file in the pattern's spelling above per pattern, in `crates/construct-styles/fill-patterns/`, built into the crate by `build.rs`. Adding a pattern is adding a file; no list and no other file changes. A file's `id` and `name` may not be another file's. They are read with the same reader and checks as a project's own pattern, and may be written in any spacing.

## The project's table

```json
{"format":1,"next_id":1001,"patterns":[ ...the project's own patterns, in ID order... ]}
```

Only the project's own patterns are stored; the standard set is the program's. `next_id` is above every ID given out. A project's own pattern may not take a name the standard set has when it is made; if a later standard pattern takes a name a project's own already has, the project's own is the one found by name. A reader refuses: a version other than 1, IDs below 1,000 or not ascending or not below `next_id`, the same name twice, a pattern or family that breaks a rule above, and any spelling the writer would not give.

## How the lines are laid

construct-drawing's `hatch` lays a pattern over a region exactly, as exact fractions of the grid, and clips the lines to it. A drafting pattern's micrometres become `micrometres x scale denominator x 6,400 / 1,000` steps and its families start at the view's origin; a model pattern's steps are used as they are, in the element's own frame (an origin and a turn). A dot is a piece of no length. Derived lines are never stored.
