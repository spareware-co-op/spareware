# The local store's file, version 1

What the one file of [the local store](README.md) holds. The rows in it are the [kit's store format](../../crates/kit-store/FORMAT.md), unchanged: this page is only how the file keeps them. A backup of a local store is the same lines of JSON as one of the shared store, and either restores into the other.

The file is an embedded database's single file (the one Cargo.toml names, at the version it pins), which keeps named tables of ordered keys, and commits each write transaction whole or not at all. The local store keeps five tables in it:

| Table | Key | Value | Holds |
| --- | --- | --- | --- |
| `meta` | text | whole number, 64 bits | `format`: this layout's version, now 1. `commit`: the number of the last commit that wrote, 0 in a new file |
| `rows` | the kit's key, as its bytes | bytes | Every row, as the kit's format says |
| `stamps` | the kit's key, as its bytes | whole number, 64 bits | The number of the last commit that wrote or deleted the key |
| `dead` | a commit number | many keys, as bytes | The keys that commit deleted, whose stamps are kept while a transaction begun before it is open |
| `files` | the file's path, as text | bytes | Every file, whole |

A commit that writes takes the next number after `commit`, writes its rows, sets the stamp of every key it wrote to that number, lists the keys it deleted under that number in `dead`, and stores the number in `commit`, all in one write transaction. When it does, it drops the stamps of deleted keys, and their `dead` entries, that no open transaction can still need: those of commits no later than the oldest open transaction's snapshot. A stamp is the only way a transaction can tell that a commit after its snapshot wrote a key it writes, which is then a conflict. So the stamps of keys still there are kept for good.

## Versions

Only a file with no tables at all is new (the database makes an empty file so): it is laid out, all five tables and both `meta` rows, in one write transaction, so a file has all of them or none. Any other file is only read when it is opened, and is refused, and left as it is, unless it is laid out as this page says. A file whose `format` is newer than the program knows is refused, saying the file's layout is newer, as the kit refuses a row it does not know. A file with tables but no `meta` table (damaged, or some other program's file of the same database), or one missing `format`, `commit` or any table, or whose `format` is no version that was ever written, is damaged. A file that is not the database's at all is refused too. To change this layout, add a version beside this one, teach the program to read both, and never rewrite a file it did not open for writing.

Every write transaction (a new file's layout, a commit, a file put) returns only once it is on the disk, and records where the file's free pages are, so that after a crash the database opens the file without reading all of it. Opening a file that is already laid out writes nothing, which keeps that record the last commit's.
