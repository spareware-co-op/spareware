# Shared service: the local store

[`kit-store`](../../crates/kit-store)'s traits in one file on one computer: for one person working alone, or an office with no internet, a server with no store cluster. The [shared store](../store) stays the default; Spare Construct's server runs on this one only when its `STACK_LOCAL_STORE` setting names a file (its `src/store.rs`). [FORMAT.md](FORMAT.md) says what the file holds.

Its transactions behave as the shared store's do: they run side by side, see their own snapshot and writes, and are told at commit that another writer got there first. `src/lib.rs` says how that is kept over an embedded database that has one writer at a time. Only one program can have the file open at once; a second is refused, saying the file is open in another program.

- `tests/promises.rs` runs on it the one suite every store runs on itself (`kit_store::promises`), the shared store and the test store included.
- `tests/local.rs` holds what only this store does: reopening, and refusing a file it must not open (held elsewhere, no file of the database's, another program's, damaged, or of a newer layout), leaving it as it was.
- `tests/crash.rs` starts a writer and kills it again and again on one file, until kills have landed inside a commit and inside a file put while each was under way, and reads everything back each time: every commit that returned is there whole, nothing of one that did not, and the file opens without the database reading all of it; a writer killed just after opening leaves such a file too.
- `src/tests.rs` shows that every write is on the disk before it returns, by counting the database's syncs, which a kill cannot show.

They need nothing running: `cargo test -p kit-store-local` in [`projects/kit/services`](..).
