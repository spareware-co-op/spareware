# Spare Construct parameter values, version 2

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) it sits in. **We may stop writing an old version. We never stop reading it.** [`src/value.rs`](src/value.rs), [`src/definition.rs`](src/definition.rs) and [`src/units.rs`](src/units.rs) are the reader library. Why every stored number is whole, and why a length counts the geometry kernel's grid steps: [note CON-A2-F3-P1](../../notes/CON-A2-F3-P1-stored-units.md).

One units system: this crate owns the program's quantities, kinds, units, typed text and display. The formula language, [construct-formulas](../construct-formulas/FORMAT.md), works in this crate's kinds, units and values and depends on it, never the reverse.

## A value

A value is stored as text, `<kind>:<payload>`. Each value has exactly one spelling: reading checks that writing the value again gives the same text, so the same values always give the same bytes and the same record hash.

A length counts grid steps of the geometry kernel: its standard step `Q0`, 156.25 nanometres, 1/6,400 of a millimetre (geometry architecture chapter 6.1). A millimetre is 6,400 steps and 0.01 mm is 64, so every size to two decimals of a millimetre is exact, and a length goes to the kernel as it is stored. An area counts square steps (40,960,000 to the square millimetre) and a volume cubic steps (262,144,000,000 to the cubic millimetre), so a product of lengths is exact. An area or a volume may end in half a step: twice the area of a polygon whose corners are grid points is always a whole number of square steps (the shoelace sum), so a floor or a room whose corners leave half a square step is exact, and so is that area times a whole length (piece A103, [note CON-A2-F3-P1-half-square-steps](../../notes/CON-A2-F3-P1-half-square-steps.md)). The `q0:` in their payloads names the step, so a version 1 number of millimetres can never be read as steps.

| Kind | Payload | Example |
| --- | --- | --- |
| `length` | `q0:` and whole grid steps, as a signed decimal integer with no plus sign, no leading zero and no `-0` | `length:q0:15360000` (2,400 mm), `length:q0:80000` (12.5 mm) |
| `area` | `q0:` and square grid steps, the same way: a whole number, or a whole number and a half written with `.5` after it (`-0.5` for minus half a step); never `.0`, and never any other decimal | `area:q0:235929600000000` (5.76 m²), `area:q0:12.5` |
| `volume` | `q0:` and cubic grid steps, the same way as an area | `volume:q0:393216000000000000000` (1.5 m³), `volume:q0:-7.5` |
| `angle` | Whole angle units of the geometry kernel, 1/2,500 of an arc-second (9,000,000 to the degree; geometry architecture chapter 17), as a signed decimal integer as for `length` | `angle:405000000` |
| `slope` | `rise/run` in lowest terms, the run above zero, a flat slope `0/1` | `slope:1/40` |
| `number` | An exact decimal with no trailing zeros, no plus sign and no `-0`, at most 28 places | `number:2.5` |
| `whole` | A whole number, as for `angle` | `whole:3` |
| `text` | The text itself, which may hold anything, colons included | `text:D01` |
| `yesno` | `yes` or `no` | `yesno:yes` |
| `choice` | The key of one of the definition's choices, never its label | `choice:oak` |
| `element` | Another element's permanent ID | `element:01JD0000000000000000000000` |
| `material` | A material's permanent ID | `material:concrete-30` |
| `link` | An http or https address as the WHATWG URL standard serialises it | `link:https://example.org/` |

A length, an angle and a whole number fit a signed 64-bit integer; an area and a volume are counted in half steps in a signed 128-bit one (a cubic metre is about 2.6 x 10^20 cubic steps), so each is at most 2^126 square or cubic steps either way (about 2 x 10^24 m², 3 x 10^17 m³), far past anything the kernel's grid, 2^40 steps across, can make. No value holds a floating-point number.

**Halves (piece A103, 29 Nov 2026).** Before it, an area or a volume held whole steps only, and a floor, room, roof or wall piece whose area fell on half a square step was refused. Every value stored before it is written and read exactly as it was: a whole area or volume has no point in its payload, so its bytes and its record's hash do not change. Only a value past 2^126 steps, which no model, typed text a person could mean or formula of a model's sizes reaches, is no longer read.

### Version 1

Version 1 (22 Nov 2026, before any record was written with it) stored a length, area and volume as whole millimetres, square millimetres and cubic millimetres, with no `q0:`: `length:2400`, `area:5760000`, `volume:1`. A payload with no `q0:` is read as version 1, in its one spelling (no plus sign, no leading zero, no `-0`), and converted exactly: 2,400 mm is 15,360,000 steps. Writing it again gives version 2's spelling, so the record's bytes change once. A version 1 length too large for 64 bits of steps (over about 1.4 x 10^15 mm) is not a stored value. Every other kind's spelling is the same in both versions.

## On an element

An element record's `props` (the cloud format, "An element") holds a value under its parameter's permanent ID: `{"H":"length:q0:13440000","M":"text:D01"}`. `props` is sorted by key. A key that is no parameter's ID is not a parameter value, and is kept and read as it was.

## A definition

A parameter's definition is a JSON row, its fields in this order:

| Field | Meaning |
| --- | --- |
| `id` | Its permanent ID |
| `name` | The name people see; never empty |
| `kind` | One of the tags above |
| `holder` | `instance` (each element has its own value) or `type` (one value on the type) |
| `choices` | For `choice` only, `[{"key","label"}]` in the order people see them, keys never empty, no key or label twice; empty for every other kind |
| `formula` | Only when the parameter's value is given by a formula over other parameters of the same element or type: the formula's text in its one spelling ([construct-formulas' FORMAT.md](../construct-formulas/FORMAT.md)). Never empty, no space at either end, and only for a kind a formula gives: `length`, `area`, `volume`, `angle`, `slope`, `number`, `whole`, `yesno`. A row without a formula has no `formula` key, so every row written before it existed keeps its bytes. This crate keeps the text; construct-formulas checks its spelling and refuses any other when it reads it. |

`{"id":"P1","name":"Height","kind":"length","holder":"instance","choices":[]}`

`{"id":"P3","name":"Leaf","kind":"length","holder":"type","choices":[],"formula":"Opening - 2 * Frame"}`

## Display settings

How values are shown is a JSON row of a project or view, one `{"unit","places"}` per measured kind, in this order: `length`, `area`, `volume`, `angle`, `slope`. Units: `mm`, `m`, `mm2`, `m2`, `mm3`, `m3`, `degree`, `percent`, `ratio`. The unit table also holds `cm`, `in` and `ft`, each a whole number of grid steps (64,000, 162,560 and 1,950,720), for formulas written with them; they are not display units, so a row naming one is refused, and typed text does not read them. Places: 0 to each unit's most, so that a shown value is always a whole number of steps and reads back: `mm` 2, `m` 5 (0.01 mm, the model tolerance), `mm2` 4, `mm3` 6, every other unit 9. A shown value is rounded half to even to its places. Typed text is never rounded to the grid: a length that is not a whole number of steps (0.001 mm), or an area or a volume that is not a whole number of half square or half cubic steps, is refused, naming the nearest value below and above. A value a formula works out is not typed text: a length it gives rounds to the nearest step, a half to the even one, and an area or a volume rounds to the nearest square or cubic step, except that one exactly halfway between two is kept as it is, since an area or a volume holds it ([construct-formulas' FORMAT.md](../construct-formulas/FORMAT.md)), so dividing a length into equal parts always gives a value. Display settings never change a stored value.

## Shared parameter file, version 1

[`src/shared.rs`](src/shared.rs) is the reader library. A shared parameter's permanent ID is a UUID in its one spelling: 36 characters, lower case, hyphenated, not all zero. The caller gives it; nothing here makes one. The file is JSON, its fields in this order: `format` (1) and `parameters`, each `{"group","definition"}` with the definition's own row (above). Parameters are ordered by group, then name, then ID (byte order). Reading checks that writing the parsed file gives the same bytes, so another spelling, another order or a repeated ID is refused. The same ID met again with another kind is refused; with the same fields it changes nothing.

`{"format":1,"parameters":[{"group":"Fire","definition":{"id":"6f1d2c3a-4b5e-4f60-8a71-92b3c4d5e6f7","name":"Fire rating","kind":"text","holder":"instance","choices":[]}}]}`

## Project parameters, version 1

[`src/project.rs`](src/project.rs) is the reader library. Fields in order: `format` (1), `parameters` (each `{"group","definition"}`, `group` null for a parameter only the project has, ordered by ID) and `bindings` (each `{"parameter","holder","default","categories"}`, ordered by parameter ID). `holder` is `instance` or `type`; `default` is null or a stored value of the parameter's kind (above); `categories` are top-level category IDs of construct-categories, ascending, at least one. Reading checks every rule again (no subcategory, a category that can hold the holder, a default of the right kind) against the project's category table, and that writing gives the same bytes.

## Project information, version 1

[`src/info.rs`](src/info.rs) is the reader library. Fields in order: `format` (1), `extras` (definition rows, ordered by ID) and `values` (parameter ID to stored value, ordered by ID). The built-in fields are text parameters with these permanent IDs: `project-info.name`, `project-info.number`, `project-info.client`, `project-info.address`, `project-info.stage`, `project-info.issue-date`. The issue date is stored as `text:YYYY-MM-DD`, a real calendar date. Reading refuses a value under any ID that is not a built-in field or an extra.

