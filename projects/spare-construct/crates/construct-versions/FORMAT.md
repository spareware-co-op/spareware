# Versions of a model, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose edit log it uses unchanged. **We may stop writing an old version. We never stop reading it.** [`src/version.rs`](src/version.rs), [`src/settings.rs`](src/settings.rs) and [`src/fold.rs`](src/fold.rs) are the reader library.

A version is a point in a project's edit log: its log number, `seq`. The model at a version is what every entry up to and including `seq` made it. Nothing of the model is copied, because the log is never erased and every record it names is kept under its hash; what is stored is only which points have been marked, and that is made of the log. A version of a model is listed by that model; the log is the project's.

## The two commands

Both are entries of the project's log, targeting the model the person has open, behind the same access check as any edit of the model (`model.edit`). Neither changes a record, so neither changes the model or any shape, and neither is a step a person can undo.

| `cmd` | `args` | What it does |
| --- | --- | --- |
| `version.save` | `comment`: text, trimmed, with at least one visible character, at most 200 characters, and no control character, no line or paragraph separator and no format character | Names the model as it stands. The entry is the version: its number is the point, its author and time are the version's, and its comment is the entry's own |
| `version.settings` | `gap_minutes`: a whole number from 0 to 1440; `count`: a whole number from 0 to 10000 | Sets the project's two rules for automatic versions, for every model of the project. 0 turns a rule off. The defaults are 15 and 200 until a setting is in the log |

The characters a comment may not hold are, by Unicode general category: `Cc` (control: a line break, a tab), `Zl` and `Zp` (the line and paragraph separators U+2028 and U+2029) and `Cf` (format: a text-direction override or mark, a zero-width space, joiner or non-joiner, a byte-order mark, a soft hyphen). A comment is read as empty when no character in it shows ink of its own, that is, when none is a letter, a number, a punctuation mark or a symbol (`L*`, `N*`, `P*`, `S*`): only spaces, only zero-width characters, a mark with nothing to sit on. Because the joiners that glue some emoji and some scripts together are format characters too, a comment cannot hold them. The categories are read from the pinned Unicode tables of the `unicode-general-category` crate (Apache-2.0), never from a table of our own.

## Every version is made of the log

A version, named or automatic, is found by [`Fold`](src/fold.rs) feeding on the entries in order, and nothing else. It reads each entry's number, time, author, model, command, arguments and whether it applied:

- A **named version** is an applied `version.save` entry, by its author at its time (`orderer_ms`), with the comment in its arguments, read as the command checked it. An entry that was turned back is not a version. The command writes no row of its own: replay the log and the same versions come back, named ones with their person, time and words.
- An **edit** is an applied entry that changed at least one piece and is not a checkpoint of the server's shapes. A claim, a release, a saved version and a published package are not edits.
- Per model, the fold keeps its last edit and how many edits there have been since its last version of any kind.
- An edit that arrives at least `gap_minutes` of the log's time after the model's last edit, with edits waiting since its last version, makes the model **as that last edit left it** a version (`why`: `gap`), by that edit's author at that edit's time.
- An edit that makes the count since the last version reach `count` makes the model as it leaves it a version (`why`: `count`), by its author at its time.
- A named version restarts the count: the model is already marked as it stands.
- `version.settings` entries that applied change the settings from their place in the log on; they never move or erase a version already marked.

## The rows

All under the project, written beside the log. They are what the fold has made of the log so far, kept so that a list does not read the whole log; they are never the truth.

| Key | Value |
| --- | --- |
| `versionpoint/<model>/<seq>` | a version, as JSON. `<seq>` is the log number in 20 digits, so the keys sort by it |
| `versionindex` | `{ "through": n, "fold": {...} }`: how far the log has been read for versions, and the fold's state there |

The rows and the index are written by the server's shape keeper as entries are ordered, in one transaction for each batch of the log, and are a function of the log: delete them and they come back the same bytes, and two servers writing them at once write the same rows. **A reader writes nothing.** A list or a look at one version reads the rows, folds the entries after `through` in memory (the ones nothing has written down yet) and answers from both, so it is never behind the log. A project with no rows lists every version, folded from its log; a read will fold at most 5,000 entries that nothing has written down, and turns back, in words, one that would have to fold more, until the keeper has written some. An index that cannot be read is an index that has read nothing.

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

## The list

A model's versions are listed newest first, a page at a time: `before` (only versions with a log number below it) and `limit` (at most 200, 50 when not said). A page that leaves older versions out says `next`, the number to ask `before` for the page after it. The rows of a page are read from the newest back through windows of the log numbers, each twice as wide as the one before, until the page is full, so a list does not read every row of a model that has many.

## Rules a reader checks

Reading refuses what writing would not give: a row with a field other than these, a `kind` or a `why` other than the words above, a row of another model, or a row under a key that is not its own number, is **skipped**: it is not read as a version, and the answer says how many rows of the page's range it skipped (`skipped`) rather than failing whole. A row written by a newer program is skipped the same way. A settings entry whose arguments do not read leaves the settings as they were. A version is opened only by a `seq` that is a version of that model, written or made by the log, and the model is rebuilt as of its point by the server's own regenerator; a model whose edition is not the one the server builds is turned back by name (the log does not keep the edition a model had at a point: issue 1479).
