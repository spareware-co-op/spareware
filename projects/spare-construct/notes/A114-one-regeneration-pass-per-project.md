# A114: One regeneration pass of a project at a time

**Status, 2 December 2026:** Built (piece A114, pull request 1458, job 13.7b of the plan). The code is `turns.rs` in `construct-regen`, used by the regenerator; its header says the same in the code's own words.

## The question

A server regenerates a project from two places: its shape keeper, after each entry of the log, and every read that must see the log regenerated first (a view, a sheet, dimensions, a plan, a section, a package, an export). Both step from the project's one cursor and write the same rows. Run at once, they built the same entries twice, and in the store one of them lost at the cursor and began again. On the real store their commits could also meet each other's locks, which the store waits out (the retry of issue 1376).

## The decisions

- **One turn per project.** A pass takes its project's turn before its first step and holds it to its last. This covers a shape keeper's pass, a read's catch-up and a rebuild. A second pass waits for the one running, then begins where it ended and finds built what it built: nothing is built twice, and what a read reads is what it read before, only built by whichever pass came first.
- **In the order asked.** Turns are handed out in the order they were asked for, so a read is never passed over by later ones.
- **Projects do not wait for each other.** A pass of one project never waits for a pass of another.
- **A pass that goes away gives its turn back.** A read whose page went away part way gives the turn back, and one dropped while it waits stops waiting. A project is held only while a pass of it runs or waits; once none is left nothing is kept for it.
- **The store's retry stays.** It is the guard for what this does not cover (below), not something this replaces.
- **A pass is still bounded.** A store that keeps refusing its commits ends a pass after the regenerator's tries, and edits that keep coming end it at the head it first found. What must know the log is regenerated passes again until it is, or says where it stopped.

## What it does not cover yet

The turns live in one regenerator, in one process. They are not shared with:

- **An operator's verify or regenerate command** run against a live store: it has a regenerator of its own, so its pass and a server's meet only in the store.
- **Two servers on one store.** Each has its own regenerator, so their passes meet only in the store too. The cursor lets one win and the others start again from where it stopped, as before. Making sure two servers never write one project at all is the plan's job 13.7 (one server per project), which is not built; this piece is job 13.7b.

## How it is tested

- `construct-regen` (`tests/one_pass.rs`): with a pass held at its commit, a read waits for the shape keeper's pass and builds nothing again, and the keeper's pass waits for a read's and begins where it ended; a rebuild waits for the running pass; a pass of another project does not wait; a pass the store keeps refusing gives up and gives its turn back. Unit tests in `turns.rs` cover waiting, order, two projects, and nothing held once every pass has gone.
- The server (`tests/one_pass.rs`): a view read made while the keeper's pass over a moved door is held waits for it, lands no pass of its own, and shows what a read made afterwards shows.
