# Versions of a model, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose edit log it uses unchanged. **We may stop writing an old version. We never stop reading it.** [`src/version.rs`](src/version.rs), [`src/settings.rs`](src/settings.rs) and [`src/fold.rs`](src/fold.rs) are the reader library.

A version is a point in a project's edit log: its log number, `seq`. The model at a version is what every entry up to and including `seq` made it. Nothing of the model is copied, because the log is never erased and every record it names is kept under its hash; what is stored is only which points have been marked. A version of a model is listed by that model; the log is the project's.

## The two commands

Both are entries of the project's log, targeting the model the person has open, behind the same access check as any edit of the model (`model.edit`). Neither changes a record, so neither changes the model or any shape, and neither is a step a person can undo.

| `cmd` | `args` | What it does |
| --- | --- | --- |
| `version.save` | `comment`: text, trimmed, not empty, at most 200 characters, no control character | Names the model as it stands. The entry is the version: its number is the point, its author and time are the version's |
| `version.settings` | `gap_minutes`: a whole number from 0 to 1440; `count`: a whole number from 0 to 10000 | Sets the project's two rules for automatic versions, for every model of the project. 0 turns a rule off. The defaults are 15 and 200 until a setting is in the log |

## Automatic versions

They are a function of the log, found by [`Fold`](src/fold.rs) feeding on the entries in order, and read nothing but each entry's number, time, author, model, command and whether it applied:

- An **edit** is an applied entry that changed at least one piece and is not a checkpoint of the server's shapes. A claim, a release, a saved version and a published package are not edits.
- Per model, the fold keeps its last edit and how many edits there have been since its last version of any kind.
- An edit that arrives at least `gap_minutes` of the log's time after the model's last edit, with edits waiting since its last version, makes the model **as that last edit left it** a version (`why`: `gap`), by that edit's author at that edit's time.
- An edit that makes the count since the last version reach `count` makes the model as it leaves it a version (`why`: `count`), by its author at its time.
- A named version restarts the count: the model is already marked as it stands.
- `version.settings` entries that applied change the settings from their place in the log on; they never move or erase a version already marked.

## The rows

All under the project, written beside the log.

| Key | Value |
| --- | --- |
| `versionpoint/<model>/<seq>` | a version, as JSON. `<seq>` is the log number in 20 digits, so the keys sort by it |
| `versionindex` | `{ "through": n, "fold": {...} }`: how far the log has been read for versions, and the fold's state there |

A named version's row is written by its command, in the entry that saves it. An automatic version's row, and the index, are written by whoever reads the list, in one transaction for each batch of the log, and are a function of the log: delete them and they come back the same bytes, and two servers writing them at once write the same rows.

```json
{"seq":41,"model":"arch-model","by":"anna","at_ms":1790000000000,"kind":"named","comment":"Issued for consent"}
```

```json
{"seq":40,"model":"arch-model","by":"ben","at_ms":1789999000000,"kind":"automatic","why":"gap","comment":""}
```

| Field | Meaning |
| --- | --- |
| `seq` | The log number: the model as every entry up to and including this one made it |
| `model` | The model's permanent ID |
| `by` | The person who made it: whoever saved it, or the author of the edit it stands at |
| `at_ms` | The log's own time in milliseconds: the entry's, as the orderer wrote it, never a clock read later |
| `kind` | `named` or `automatic` |
| `why` | For an automatic version only: `gap` or `count` |
| `comment` | A named version's words; `""` for an automatic one |

## Rules a reader checks

Reading refuses what writing would not give: a row with a field other than these, or a `kind` or a `why` other than the words above, is not read as a version. A settings entry whose arguments do not read leaves the settings as they were. A version is opened only by a `seq` that has a row for that model.
