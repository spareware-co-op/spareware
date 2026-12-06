# CON-A3-F3-P2: selecting many elements, and deleting a selection in one step

Parts CON-A3-F3-P2 (picking) and CON-A20-F3-P3 (selection tools) of [FEATURES.md](../FEATURES.md). Piece A147 (job 25.1). Status: the server's half is built, `modify.delete` in `construct-api` (`src/cloud/deleting.rs`, and one `Tool::deletion` answer in each tool whose kind has a delete command of its own). The command form is in [construct-model's FORMAT.md](../crates/construct-model/FORMAT.md), "Commands" and "Modify". The page's half (a selection of many elements, window and crossing boxes, Tab cycling, hover, the count and the filter by category, select all instances, select previous) is the next pieces of the job.

## The question

A person selects many elements and acts on them at once: moves, turns, mirrors, copies or arrays them, or deletes them. The modify commands already take a list of elements and write it as one entry. Deleting is different: every kind is deleted by its own command (a roof by `roof.delete`, a text note by `text.note.delete`, a wall or a floor by `element.delete`), each doing more than taking a pointer away (a room separation line's rooms are found again, a sheet takes its viewports). How is a selection of any kinds deleted as one entry, one undo step, all or nothing, without a list of kinds that each new kind must be added to?

## Decisions

1. **One command, `modify.delete`, with the modify commands.** It takes `elements`, as they do, and the page sends it for a selection of two or more; one element is still deleted by its own command, as before. One entry is one undo step whatever it wrote ([`undo`](../crates/construct-api/src/cloud/undo.rs)), so one undo brings the whole selection back.
2. **Each element by its own kind's command, found by asking the tools.** A tool answers `Tool::deletion(record)` for a record of its own kind that its own command deletes and `element.delete` refuses: the command and its arguments. `modify.delete` asks the tools in the list's order and runs the first answer, else `element.delete`, through the same dispatch as any edit (`Tools::apply`), so each runs behind its guards and refuses in its own words. Nothing in `deleting.rs` names a kind: a new kind is deleted with a selection once its tool answers. Kinds whose records `element.delete` refuses and no tool answers for (styles, schemes, templates, schedules, sheets, viewports) are refused in those words.
3. **All on one staged transaction.** Every element's command writes through the one `Staged` transaction of the entry (`transaction.rs`); the first refusal is the entry's refusal and the transaction is dropped, so nothing is written. Running each command nested in a staged transaction of its own is not possible in a type-checked async dispatch (the nesting has no end), and is not needed: a refusal ends the whole command.
4. **Referrers first.** An element goes before every element named that it refers to: a door before its wall (its host), anything before what one of its references points into. Otherwise the lowest ID first, and in a ring the lowest ID of the ring. So a wall named with its door is deleted, in whatever order the IDs come, and the same request on the same model runs in the same order on every machine. An element an earlier command deleted with it is passed over.
5. **What is hosted goes with its host.** Changed by main, 6 Dec 2026, after reading the other program (2027): deleting a wall deletes its door in the same step, with no question. So `modify.delete` adds everything hosted on what it names, however deep, before it orders the deletes; one undo brings all of it back. `element.delete` alone still refuses a host; the page deletes through `modify.delete`.
6. **The entry's record is one change per piece**: its first before and its last after, in the order first changed; a piece put back as it was is left out; the last claim of each piece. Undo puts each piece back from that.
7. **Limits.** At most 10,000 elements at once, as a modify copy; no elements named, a name that is no ID, and an element not in the model are refused in words.

## Shared lists touched

The tool list in `src/cloud/mod.rs` (the new module and its tool, last), and the `Tool` trait and the list's macro in `src/cloud/tool.rs` (the `deletion` answer). Each tool's answer is in its own file.

## Not covered yet

- `element.delete` reads the document to check what an element hosts, once per element, so a selection of thousands is slow; a host check that reads once per entry is for job 25 when the page sends such selections.
- Picking in the 3D view, and the page's selection itself, are the next pieces of job 25.1.
