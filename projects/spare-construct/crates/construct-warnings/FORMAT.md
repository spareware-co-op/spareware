# Warnings, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3: the one shape in which a model's problems are read. **Nothing here is stored.** The list is worked out from the document each time it is asked ([`src/lib.rs`](src/lib.rs), `warnings`), so it is always the list for the document as it stands, and undo and redo need nothing of it. The decisions behind it are in [the warnings note](../../notes/CON-A2-F7-P1-warnings.md).

## A warning

| Field | Value |
| --- | --- |
| `identity` | The kind and the elements, joined with `\|`: `wall.overlap\|W-1\|W-2`. The same problem has the same identity for as long as it lasts, however the rest of the model changes |
| `kind` | A stable name: `room.not_enclosed`, `room.redundant`, `wall.overlap`, `wall.unjoined_at_angle`, `insert.crosses_joined_wall`, `dimension.reference_missing`, `dimension.reference_parallel` or `dimension.out_of_range` |
| `severity` | `notice`, `warning` or `error`; every kind is `warning` |
| `elements` | The permanent IDs of the elements involved, in the order the kind states |
| `words` | A plain sentence for people |

| Kind | Elements | Found when |
| --- | --- | --- |
| `room.not_enclosed` | The room | The walls of its level do not close round its point (construct-rooms' `NotEnclosed`) |
| `room.redundant` | The redundant room, then the room that keeps the space | A second room whose loop is the same as an earlier room's (construct-rooms' `Redundant`): it has no area of its own |
| `wall.overlap` | The two walls, lower ID first | Two walls on one level have exactly parallel reference lines and outlines that share a region of positive area |
| `dimension.reference_missing` | The dimension, then the element it references | A reference of a dimension cannot be found in its view (the element or the feature is gone, or it has no place there) |
| `dimension.reference_parallel` | The dimension, then the element it references | A line reference runs along the dimension's offset line, so it has no place along it |
| `dimension.out_of_range` | The dimension, then the element it references | A value or a point of a dimension does not fit the kernel's grid |
| `railing.low` | The railing | The railing's top rail is lower than the least barrier height of its category (construct-railings' FORMAT.md), measured from the pitch line on a flight; one warning for the first piece that breaks it |
| `railing.opening` | The railing | An opening a sphere of its openings rule passes, or one wider than the rule's most; one warning for the first place |
| `railing.handrail` | The railing | A handrail on a stair's flight whose top is outside the rule set's handrail heights above the pitch line |
| `column.grid_released` | The column | A column stood on grid lines that were deleted: it keeps its place as a point, and the note stays until the column is moved |
| `wall.unjoined_at_angle` | The wall built unjoined, then the wall it is joined with | A wall at an angle with doors, windows or openings in it is joined to another wall: for now its builder makes it as if that joint were not there, on every edition, page and server alike (interim, until piece A91 part 5 makes such joints) |
| `insert.crosses_joined_wall` | The door, window or opening; its host wall; the joined wall | A wall on the host's level, not parallel to it, whose outline meets the host's and stands across a positive length of the stretch of the host the insert's opening takes |

## The list

By kind name, then by the elements' IDs, ascending, each identity once. A model with no problems gives an empty list. The server reads it at `GET /api/projects/<project>/models/<model>/warnings` (the right to read the model), as `{"warnings": [ {identity, kind, severity, elements, words}, ... ]}`.

```json
{"warnings":[{"identity":"room.not_enclosed|R-900","kind":"room.not_enclosed","severity":"warning","elements":["R-900"],"words":"Room 101 Studio is not enclosed: the walls round its point do not close"}]}
```

A new kind is one more entry in `RULES`; it needs a name that is never reused for another problem.
