# Shared service: the local store

[`kit-store`](../../crates/kit-store)'s traits in one file on one computer: for one person working alone, or an office with no internet, a server with no store cluster. The [shared store](../store) stays the default; Spare Construct's server runs on this one only when its `STACK_LOCAL_STORE` setting names a file (its `src/store.rs`). [FORMAT.md](FORMAT.md) says what the file holds.

Its transactions behave as the shared store's do: they run side by side, see their own snapshot and writes, and are told at commit that another writer got there first. `src/lib.rs` says how that is kept over an embedded database that has one writer at a time. Only one program can have the file open at once; a second is refused, by name.

- `tests/promises.rs` runs on it the one suite every store runs on itself (`kit_store::promises`), the shared store and the test store included.
- `tests/local.rs` holds what only this store does: reopening, refusing a file it must not open, and its transactions' own conflicts and pages.
- `tests/crash.rs` starts a writer, kills it in the middle of a commit five times over on one file, and reads everything back each time: every commit that returned is there whole, and nothing of one that did not.

They need nothing running: `cargo test -p kit-store-local` in [`projects/kit/services`](..).
