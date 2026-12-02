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

A program that opens a file whose `format` is newer than it knows refuses it by name, as the kit refuses a row it does not know, and leaves it as it is. A file with no `meta` table is new and gets version 1; a file that is not the database's at all is refused and left as it is. To change this layout, add a version beside this one, teach the program to read both, and never rewrite a file it did not open for writing.
