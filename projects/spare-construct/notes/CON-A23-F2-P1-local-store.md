# CON-A23-F2-P1: The local store (one file, no store cluster)

**Status, 2026-12-03:** Decided for the build (piece A125, plan job 22.1). [kit-store-local](../../kit/services/store-local) is the store; the server's `src/store.rs` chooses it when the `STACK_LOCAL_STORE` setting names a file, and otherwise the shared store, as before. It is the first half of running our own server: the install for an office's machine and the program for one computer (plan jobs 22.2 and 22.3) come next, on top of it.

## The question

Note K08 put every firm's projects in one co-op cloud, on a store cluster and a file store, and that stays the default. The owner asked for the same program to run where there is no internet: on an office's own network, and on one computer alone. Neither place can be asked to run a store cluster. The server already reaches the store only through `kit-store`'s two traits, `Kv` (an ordered map with snapshots and transactions) and `FileStore`, so the question was what answers those traits in one file on one computer, keeping every promise the shared store keeps, and staying whole when the program or the computer stops in the middle of a write.

## The decisions

- **An embedded database in one file answers the traits, and we write no storage engine.** It is a well-used crate in pure Rust under MIT OR Apache-2.0, pinned in Cargo.toml, with no dependency of its own but the C library's file calls. It keeps ordered tables in one file, commits a write transaction whole or not at all (copy-on-write pages and a checksummed commit), holds the file with a lock so a second program can't open it, and lets any number of readers each keep their own snapshot while one writer writes. Kept apart: a store made of a folder of files (not one file a person can copy), and one built on a C library (more to build on every platform than this needs).
- **Transactions behave as the shared store's do.** `Kv` lets transactions run side by side and tells the one that loses at commit that another writer got there first; the database has one writer at a time, whose transactions wait for each other. So a transaction here is one of the database's snapshots plus the writes it holds itself, and its commit is one short write transaction that first checks every key it writes: each key carries a stamp, the number of the last commit that wrote or deleted it, and a stamp newer than the transaction's snapshot is a conflict, and nothing lands. A deleted key's stamp is kept until no transaction begun before the delete is open, then dropped by a later commit. What ruled out a one-writer store for project storage (ARCHITECTURE.md's decisions) is therefore met: only the commit itself waits, and it is short.
- **The files go in the same file.** One person's whole project, rows and files, is the one file: nothing to keep beside it.
- **The rows are the kit's format, unchanged.** The file's own layout ([FORMAT.md](../../kit/services/store-local/FORMAT.md), version 1) only says where the rows, stamps and files sit. A backup of either store is the same lines of JSON and restores into the other, which is how a project moves between them until job 22.5's moves.
- **One suite for every store.** The promises the shared store's tests and the test store's tests each held are now one suite in `kit-store` (`kit_store::promises`, behind a test-only feature), run on the test store, the shared store, the local store, and the server's own store type. A new store, or a new promise, is written once.
- **A commit that fails may have landed, unless it was rolled back.** The database says a commit that fails after it began to write may already be on disk, so that is `Undetermined`, as on the shared store; a commit it rolled back is `Unavailable`.
- **Crash safety is tested by killing.** A test starts a writer in a second process, kills it while a commit is under way, five times over on one file, and reads everything back each time: every commit that returned is there whole, and nothing of the one that was cut off.

## What is not done yet

- Only one program opens the file at a time, so one server serves it; the office install (job 22.2) runs that one server for the office's browsers.
- Nothing compacts the file: space freed by deletes is reused, not returned to the disk.
- A new major version of the database crate may change its file; moving to one means a tested upgrade of the file, never a silent one.
- CI runs the local store's tests on Linux only; they have not yet run on Windows or macOS.
