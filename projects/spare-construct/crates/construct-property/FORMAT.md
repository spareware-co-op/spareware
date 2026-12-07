# Property lines, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a property line uses unchanged and the [parameter values](../construct-params/FORMAT.md) whose length and angle spellings it uses. **We may stop writing an old version. We never stop reading it.** [`src/lib.rs`](src/lib.rs) is the reader library.

## A property line

A property line, the boundary of a lot ([`src/lib.rs`](src/lib.rs)), is one element record of kind `property.line`, on the origin, `level` `0`, `references` `[]`, `props` `{"@category":"3100"}` (property lines), and a recipe (`owner` `construct`, `schema` 1, `op` `property.line`, `op_version` 1) in one of two forms.

| Argument | Value |
| --- | --- |
| `start` | Its first corner, `[x, y]` in grid steps within construct-solver's reach |
| `sides` | A sketched line: its sides in order, each `{"to":[x,y]}` for a straight side, or `{"large":<bool>,"radius":<length>,"to":[x,y],"turn":"left"\|"right"}` for an arc (`turn` the way it turns as it is run, `large` whether it sweeps more than half a turn) |
| `rows` | A table instead: its rows in order, each `{"bearing":<angle>,"distance":<length>}`, an arc's with `"radius":<length>,"turn":"left"\|"right"` (its distance and bearing then its chord's, and it sweeps the short way) |
| `close` | With `rows` only: whether a last straight side runs from the last row's end back to the start |
| `setbacks` | `[]`, or one length for each side of a line that closes (the closing side of a table counted), each from 0 to 100 km |

A bearing is construct-params' stored angle (`angle:<units>`, 9,000,000 units to the degree), clockwise from the project's north (the plan's `+y`), from 0 up to a full turn. Lengths are in construct-params' stored spelling. A table's corners are worked out, not stored: each row's leg is the point at its distance along its bearing, each coordinate the nearest grid step (construct-dimensions' whole-number trigonometry), added to the corner before. An arc row whose two rounded ends stand further apart than twice its radius takes half the distance between them as its radius.

A recipe is refused, never repaired, when it is not in this one spelling, or when: it has no side or more than 1,000; a distance or radius is not above zero or is above 100 km; a side ends where it starts; an arc's radius is shorter than half its chord; a corner is beyond the grid's reach; two straight sides cross or touch away from a corner they share, or a side runs back along the one before it; `close` is true and the rows end at the start already; setbacks are given for a line that does not close, or not one for each side.

```json
{"id":"PL-1","document":"doc","kind":"property.line","name":"Lot 1","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"property.line","op_version":1,"args":{"close":true,"rows":[{"bearing":"angle:0","distance":"length:q0:192000000"},{"bearing":"angle:810000000","distance":"length:q0:128000000","radius":"length:q0:96000000","turn":"right"},{"bearing":"angle:1620000000","distance":"length:q0:192000000"}],"setbacks":[],"start":[0,0]}},"props":{"@category":"3100"},"references":[]}
```

Its area (when it closes), its misclosure and its length are worked out, never stored.
