# A223: each crate runs the sections that use it

Piece A223, issue #1647. The owner: "test only what changed ... each fix gets a test made for it, plus the parts it touches; on GitHub too".

## The question

Which sections of the two-browser test does a change to a crate run, so that the answer is true (a section that uses the crate runs; one that does not, does not) and stays true as sections are added?

## What the plan does today (measured 7 Dec on main 1809d852a)

`server/tests/browser/select.mjs` has two modes.

- **Main's run on a push** (`STACK`): every section runs when a change reaches a crate any `STACK` path is in. `STACK` holds the server's crate and the edit path (`construct-api`, `construct-regen`, `construct-model`, the kit crates and more), and every product crate is built into the server, so nearly every product change runs every section. #1638's diff (construct-modify, and construct-api's `cloud/modify.rs`, `cloud/trimming.rs`, `cloud/mod.rs`) chooses 86 of 86.
- **A pull request's run** (`--targeted`, #1630): a crate's reach stops at the stack's crates, and a section runs when its Covers lines name the file changed or a crate it reaches. #1638's diff chooses 7 sections, each run alone (Wall handles; Move, copy, rotate, mirror and array; Detail drawing; Fill patterns; Sloped glazing; Select many; Align and offset). Two of its files, `cloud/mod.rs` and `cloud/trimming.rs`, are named by no Covers line, so they run **no** section: the rule "code no section claims runs every section, never none" does not hold in this mode.

Neither mode checks that a section's Covers lines are true. Fill patterns is chosen for #1638 because its Covers names construct-modify files; whether it uses them is not known from anything the plan reads.

## Options

1. **Covers lines say which crates a section uses, and a check proves them.** A section's Covers lines name the crates (or files) it uses, as now. During main's every-section run, the runner records the commands each section's pages sent: the log entries the server ordered between the section's start and end. The server's tool registry (`cloud/mod.rs`'s `tools!` list) says which tool module runs each command, by its `COMMANDS`. That module's `use construct_*` / `use kit_*` lines say which crates it calls. A check fails main's run, naming the section, the command and the crate, when a section sent a command whose crates its Covers lines do not reach. The selection reads Covers lines only. The check keeps them true, and it runs whenever a section's text changes, so a new section is checked on its own pull request.
2. **A measured map instead of Covers lines.** The same recording becomes the selection's input: section → commands → tool modules → crates, saved by main's run with its states. This is true by construction for commands. It says nothing of a section's reads (`/filled`, `/parameters`, schedules), whose routes also call crates. It is also empty for a section that has not yet been run on main, and stale for one changed since. Covers lines still name the reads.
3. **Static reading of what a section sends.** A section drives the page through clicks, so the commands it sends cannot be read from its text without running it. Rejected.

## Recommendation: option 1, with these rules

1. **STACK** keeps only what every section truly runs on:
   - the test's runners and the workflow (`TARGETED_STACK` today);
   - the server's start-up and routing (`server/src/`, `server/Cargo.toml`, `server/build.rs`, `server/config/`, `server/scripts/`, `server/src/seed.rs`, `server/examples/`);
   - the channel, store and sync (`kit-core`, `kit-ops`, `kit-store`, `kit-sync`, `projects/kit/services/`, `construct-transport`);
   - the command layer's shared files in construct-api (`cloud/tool.rs`, `cloud/commands.rs`, `cloud/transaction.rs`, `cloud/undo.rs`, `cloud/deleting.rs`, and `cloud/mod.rs` outside its per-tool lines, below);
   - the page core (`app/core/`, `app/connect.js`, `app/connect.css`, `app/head.html`, `app/body.html`, `demo/index.html`, `app/tools/index.js`, `app/pkg/`, `/design/ribbon/`, `/design/vendor/`).

   The records and regeneration crates (`construct-model`, `construct-elements`, `construct-regen`, `construct-shapes`, `construct-params`, `construct-types`, `construct-categories`, `construct-wasm`, `/projects/engines/`) leave STACK. Every section does build elements, but a change inside one of them changes what some kinds of element do, and the sections that make those kinds name them. To check that, construct-regen and construct-shapes get the same proof as tool modules, by the element kinds each section's commands make (open risk 2).
2. **One rule for both modes.** A crate's reach stops at the stack's crates in main's runs too (today it stops only in targeted runs). A change to a crate runs the sections whose Covers lines name it, or name a crate that depends on it, short of the stack.
3. **Never none, in both modes.** A path that is in a crate built into the server, or a page module, and that no Covers line reaches runs every section. Today a targeted run runs none for it.
4. **Per-tool lines of `cloud/mod.rs`.** A changed hunk of `cloud/mod.rs` that only adds or removes a tool's `pub mod <tool>;` line and its line in `tools!` is that tool's change: it runs the sections of that tool's module. It also runs the sections of every command the tool guards (its `GUARDS`), because the guard order decides refusals there. Any other change to `cloud/mod.rs` is the stack's. #1638's `cloud/mod.rs` change adds trimming, whose `GUARDS` is empty, so it runs trimming's sections only.
5. **The proof.** The runner writes `section-commands.json` (section label → commands sent) on every run, and the check runs after main's every-section run and after any run that included a changed section. For each command it finds the tool module by `COMMANDS` and the crates by `use` lines. It fails a section whose Covers lines reach none of those crates, and says what to add.

## Proofs asked for (main, 18:3x)

- #1638's diff: only the sections that send trimming, modify or align commands, plus those whose Covers name construct-modify for a reason the check confirms. "Fill patterns" stays only if the check finds it sends a modify command; otherwise its Covers line goes.
- A construct-regen change: the sections whose commands make the element kinds of the changed regeneration code.
- Mutants of the new selection rules killed (Stryker is not pinned here; the rules are plain functions in select.mjs, tested by select.test.mjs, and mutated with the repository's mutation runner for JavaScript if one exists, otherwise by hand-listed mutants in the test, each named).

## Open risks

1. Reads are not commands. A section that only reads a crate's output through a route (`/parameters`, `/schedules`) is not proved by option 1. Routes live in `server/src/` (stack) and call crates directly. A second recording of the routes each section hit (the server's request log already carries the path and request id) would close it, in the same check.
2. Regeneration crates are reached by element kind, not by command. Mapping a command to the kinds it makes needs the command's records, which the log entries carry (`changes[].piece` and each record's `kind`). The check can read them from the run's log.
3. Main's every-section run stays the gate for anything a Covers line misses: it runs on every push, and the check fails there first.
