# A saved selection's stored form

A saved selection is one element record (construct-model's `Element`, FORMAT.md beside it), written
by `SelectionSet::to_record` and read back by `SelectionSet::from_record`, which refuses anything
the writer would not give: one saved selection has one byte string.

| Column | Value |
| --- | --- |
| `kind` | `selection-set` |
| `name` | its name, trimmed, never empty; unique in its document, compared exactly |
| `level` | `0` |
| `placement` | `{"x":0,"y":0,"z":0}`: it has no shape |
| `recipe` | Spare Construct's own operation `selection-set`, version 1, no arguments |
| `props` | one key, `@members`: the members' IDs, sorted, each once, joined by `;`; nothing when none is left (a new one has at least one) |
| `references` | none |

It has no `@category`: the real program gives a selection filter none. A member deleted later
stays listed; the page chooses only the members still in the model, so undoing the delete brings
the element back into the set.

```json
{"id":"S-1","document":"DOC-1","kind":"selection-set","name":"Two walls","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"selection-set","op_version":1,"args":{}},"props":{"@members":"W-1;W-2"},"references":[]}
```

The format's version is the recipe's `op_version`. A change of format is a new version, and the
reader of the old one stays.
