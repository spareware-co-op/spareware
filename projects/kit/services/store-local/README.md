# Shared service: the local store

[`kit-store`](../../crates/kit-store)'s traits in one file on one computer: for one person working alone, or an office with no internet, a server with no store cluster. The [shared store](../store) stays the default; Spare Construct's server runs on this one only when its `STACK_LOCAL_STORE` setting names a file (its `src/store.rs`). [FORMAT.md](FORMAT.md) says what the file holds.

Its transactions behave as the shared store's do: they run side by side, see their own snapshot and writes, and are told at commit that another writer got there first. `src/lib.rs` says how that is kept over an embedded database that has one writer at a time. Only one program can have the file open at once; a second is refused, saying the file is open in another program. On Linux and macOS the file is readable and writable by its owner alone, made so when it is new and again whenever it is opened, as it may keep password hashes; on Windows a new file takes its folder's permissions.

A file put is a write of the database's own, so it holds that one writer while the whole file is written and reaches the disk: the store's commits wait behind a large file put.

Keep the file on a disk of the computer that opens it, never on a network drive: that one program has the file, and that a write is on the disk when it returns, rest on the file's lock and the disk's sync, which a network drive may not keep.

- `tests/promises.rs` runs on it the one suite every store runs on itself (`kit_store::promises`), the shared store and the test store included.
- `tests/local.rs` holds what only this store does: reopening, the file its owner's alone, and refusing a file it must not open (held elsewhere, no file of the database's, another program's, damaged, or of a newer layout), leaving it as it was.
- `tests/crash.rs` starts a writer that puts a file and then commits the rows naming it, as the server does, and kills it again and again on one file, until at least one kill has come after a commit was announced that then did not land, and one after a file put was announced that then did not land. It reads everything back each time: every commit that returned is there whole, nothing of one that did not, every file a landed commit names is there whole, and the file opens without the database reading all of it; a writer killed just after opening leaves such a file too. A file written without the record that spares that full read, killed in a commit, does need it, which shows the test can see one.
- `src/tests.rs` shows that every write is on the disk before it returns, by counting the database's syncs, which a kill cannot show.

They need nothing running: `cargo test -p kit-store-local` in [`projects/kit/services`](..).
