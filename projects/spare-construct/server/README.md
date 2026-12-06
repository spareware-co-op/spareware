# Spare Construct's cloud server

The real server for the Spare Construct app, running now as a test server. It is the thin program that wires the kit's generic crates and Construct's own into one server. It runs on one free server today and moves to three by changing settings, not code ([deploy/README.md](deploy/README.md)). Decisions are in note [K08](../../kit/notes/K08-cloud-foundation.md).

What it does:

- **Browser only.** No model file. The page loads only the pieces in view and keeps them by hash in the browser's cache.
- **The model is pieces in TiKV**, changed only through one ordered edit log per project ([note A05](https://github.com/spareware-co-op/spareware/pull/168)'s design, following Replicache and Figma's published method).
- **Access is rows, checked by Cedar on every request.** The web layer can't reach the store: every read and write goes through [`Service`](src/service.rs), which asks first.
- **Every write goes through a log.** The directory has one too, so seed data and administrators use the same doors as everyone. The exceptions are in K08, with why.
- **Undo is a new entry in that log,** never a removal: `edit.undo` puts back what the person's own last step changed, from the before and after values its entry recorded, and is turned back whole if someone else has changed one of those values since. Each person's order of steps is read from the log, so it survives a restart. The rules are in [Construct's format](../crates/construct-model/FORMAT.md), "Undo and redo".
- **The hierarchy:** people, hubs, projects, teams, WIP, Shared and Consumed folders, and bridges between hubs (CON-A25, CON-A26).

### Shapes

Elements are recipes, and shapes are built from them. Boxes are a stand-in behind the same shape the geometry kernel will use, so swapping them changes one module and not the data layout, the edit log or the app.

- **One interface.** [`Geometry`](../crates/construct-model/src/geometry.rs) is the one join: a recipe goes in, and a body, bounds, named faces and display meshes come out. The stand-in is [one implementation](../crates/construct-regen/src/stand_in.rs), and [`construct_regen::geometry`](../crates/construct-regen/src/lib.rs) is the one line that picks it.
- **Inputs are the truth.** An element's record holds its recipe, and edits carry inputs and before and after values. A built shape is a derived record named by the content ID of its canonical bytes: delete them all and the log makes the same bytes again.
- **The server and the browser both build through it.** The browser runs the same code compiled to WebAssembly ([`construct-shapes`](../crates/construct-shapes)). After each pass the server writes a checkpoint of the bodies it built into the log, and every browser compares them with its own, so a mismatch is caught from day one (note A05). A server built with the `kernel` feature and run with `STACK_GEOMETRY=kernel` builds with the geometry kernel's builder over solidcore's engine, and the page builds such a document with the same builder over the same engine, its own package ([`shapes-kernel`](shapes-kernel)), loaded the first time a document's edition names the kernel; the same bytes natively and in the browser is [tests/browser/same_bytes.mjs](tests/browser/same_bytes.mjs)'s check ([note](../notes/CON-A3-F1-P1-kernel-in-the-browser.md)).
- **Shapes per body, display meshes by level of detail,** with large ones in file storage, linked by hash.
- **Room for what comes next:** a door is hosted on a face of a wall by persistent name, each document records its kernel edition, and links go by document reference. A browser that can't run a document's edition is a viewer of the stored shapes.

[tests/swap.rs](tests/swap.rs) runs the whole server on a second, different shape generator, then compares the stores: same keys, same log.

### Formulas

A parameter can be given by a formula of others, such as `Width - 2 * Frame` ([construct-formulas](../crates/construct-formulas)). The formula is stored, in its one spelling, in the parameter's definition in the model's parameters record; its value is never stored. The server works it out wherever it is read, through the one reader the commands and the regenerator share ([`construct_regen::parameters`](../crates/construct-regen/src/parameters.rs)), from the element's own values, its type's and the defaults, in the order they depend on each other. A change to any of those inputs is an ordinary edit of that input, and the regenerator builds again every element whose shape reads a parameter of the type or the table that changed, so the value follows everywhere: the properties palette, the Types dialog and the shapes. A formula is checked when it is defined, changed or bound; a value for it is refused; renaming a parameter rewrites the formulas that use it in the same entry; and an edit that would make a formula fail (a division by zero) is refused with the reason. The rules are in [Construct's format](../crates/construct-model/FORMAT.md), "Formulas".

**The page is the Spare Construct demo.** The server sends [the demo's own file](../demo/index.html) unchanged and adds [app/connect.js](../app/connect.js), so the ribbon, palettes, view tabs and status bar are the real ones and stay in step with the demo. Connected to live data: sign-in, the hub switcher, the project list, WIP, Shared and Consumed folders in the project browser, the plan and 3D views, properties, the Wall and Door tools (a wall is drawn of a wall type chosen in the properties palette, `wall.draw` through the log; the types, their layers and the materials' colours are read at `/wall-types`, and a recipe that reads records is filled at `/filled/<element>`, both under `/api/projects/<project>/models/<model>/`), the Floor tool (a floor is sketched by clicks, its edge and any holes, of a floor type chosen in the properties palette, `floor.create` through the log; the types are read at `/floor-types` under the same path, and a selected floor shows what the server works out of it read-only, sets its slope by an arrow drawn in the plan with two heights (`floor.slope`, `floor.slope.clear`) and its slab edges on picked sides (`floor.edge`, `floor.edge.remove`), and shows the sloped floor's highest and lowest points and top area and each slab edge's length and volume), Workshop's parts and assembly (elements found by kind, at `/api/projects/<project>/models/<model>/kind/<kind>`), an element's category, type and parameters with units (at `/api/projects/<project>/models/<model>/parameters/<element>`, changed by `element.param` through the log), the Types and Project parameters dialogs (the ten parameter and type commands through the log; their lists are read at `/catalog`, `/project-parameters` and `/types?category=<id>` under `/api/projects/<project>/models/<model>/`), formula parameters (a formula typed in the Project parameters dialog goes to `parameter.define` or `parameter.change` as typed; the server checks it with construct-formulas, stores it in its one spelling and works its value out wherever it is read, so the properties palette and the Types dialog show that value read-only beside its formula, or the reason it has none, and the page works nothing out), the view commands (`view.create`, `view.rename`, `view.set`, `view.duplicate`, `view.delete` through the log; the model's views are read at `/views` and what one shows at `/views/<view>` a view's graphics rules, with how each category looks in the view and what a rule may name, at `/views/<view>/graphics`, the model's view templates at `/view-templates` (with their graphics at `/view-templates/<template>/graphics`), the filters of a view or of a template at `/views/<view>/filters` and `/view-templates/<template>/filters`, a view's per-element overrides at `/views/<view>/overrides`, and a floor plan drawn from the stored model at `/views/<view>/plan` (an SVG, penned, filled and shown as the view's graphics rules say, answered only by a server built with the `kernel` feature, which links the engine that cuts; any other says so), under `/api/projects/<project>/models/<model>/`; the seed makes a floor plan for each level; the page's project browser lists them live, makes, renames and deletes them through these commands, and shows an open plan as the server draws it), the schedule commands (`schedule.create`, `schedule.rename`, `schedule.fields`, `schedule.filters`, `schedule.sorting`, `schedule.delete` through the log; the model's schedules are read at `/schedules` and one with its rows at `/schedules/<schedule>` under `/api/projects/<project>/models/<model>/`, the rows worked out from the elements on every read and stored nowhere, with the fields the category offers; `/schedule-categories` lists the categories a schedule may list; the page's Schedules group makes, renames and deletes them through these commands and shows a table read again after every entry of the log), the Levels dialog (the level commands through the log, the list read at `/levels`; the plan shows the chosen level, and a new element is tied to it), grids and reference planes (found by kind, `grid` and `refplane`, and drawn under the elements, a linked model's too; the Grid tool sends `grid.create` with no name, so the server gives the next one; a selected grid is renamed in the properties palette, its ends are dragged to `grid.reshape`, and Delete sends `grid.delete` or `plane.delete`; `element.delete` refuses them, naming those), Undo and Redo in the quick access bar and on Ctrl+Z and Ctrl+Y (each `edit.undo` or `edit.redo` through the log, reversing only the person's own steps; what they can undo is read at `/api/projects/<project>/models/<model>/undo`), Share, Bridge, Take in, and links. Everything else in the demo says it isn't connected yet, rather than showing sample data.

## Where everything is

| Part | Holds | Tested by |
| --- | --- | --- |
| [`kit-core`](../../kit/crates/kit-core) | Permanent IDs. No dependencies, because the geometry kernel reads this crate | Unit tests |
| [`kit-ops`](../../kit/crates/kit-ops) | The log entry, the format kept forever, the access question | Unit tests, recorded samples, fuzzing |
| [`kit-store`](../../kit/crates/kit-store) | The generic key layout ([FORMAT.md](../../kit/crates/kit-store/FORMAT.md)), versioned rows, the storage traits, a test store with injected faults | Unit tests, fuzzing |
| [`kit-sync`](../../kit/crates/kit-sync) | The orderer, claims, replay, the live channel's rules | [Failure tests](../../kit/crates/kit-sync/tests/failures.rs), fuzzing under random faults |
| [accounts](../../kit/services/accounts) | People, Cedar, sign-in, sessions, and the passwords of accounts a server keeps itself | [People tests](../../kit/services/accounts/tests/people.rs), [password tests](../../kit/services/accounts/tests/password.rs), [directory entries](../../kit/services/accounts/tests/directory_entries.rs) |
| [store](../../kit/services/store) | The traits on TiKV and `object_store` | [Promises](../../kit/services/store/tests/promises.rs) and [load](../../kit/services/store/tests/load.rs), on real TiKV |
| [store-local](../../kit/services/store-local) | The traits in one file on one computer, with no store cluster, chosen by `STACK_LOCAL_STORE` ([FORMAT.md](../../kit/services/store-local/FORMAT.md)) | [Promises](../../kit/services/store-local/tests/promises.rs), [a writer killed mid-write](../../kit/services/store-local/tests/crash.rs), [the server on it](tests/local_store.rs), [the server's store on both stores](tests/store.rs) |
| [`construct-model`](../crates/construct-model) | The geometry interface, elements, rows and Construct's tables ([FORMAT.md](../crates/construct-model/FORMAT.md)) | Unit tests, fuzzing |
| [`construct-levels`](../crates/construct-levels) | Levels as elements, ties to them, and how the old integer level reads ([FORMAT.md](../crates/construct-levels/FORMAT.md)) | Unit tests, and [levels.rs](../crates/construct-api/tests/levels.rs) |
| [`construct-regen`](../crates/construct-regen) | The stand-in, the display shape of grids and reference planes, which both builders use (`datum`), the regenerator that keeps derived shapes up to date, and how records hold categories, types and parameter values, which the commands read the same way | Unit tests, and [shapes.rs](../crates/construct-api/tests/shapes.rs) and [parameters.rs](../crates/construct-api/tests/parameters.rs), on two generators |
| [`construct-grids`](../crates/construct-grids) | Grid lines and reference planes: names and the next-name rule, straight and arc geometry in exact lengths, crossings, nearest grid, and their stored records ([FORMAT.md](../crates/construct-grids/FORMAT.md)) | Unit tests, and [grids.rs](../crates/construct-api/tests/grids.rs) |
| [`construct-api`](../crates/construct-api) | With its `cloud` feature: Cedar's rules, element commands, parameter and type commands (formula parameters among them), level commands, wall types and drawing layered walls, floor types and floors from a boundary, view commands, schedule commands, the grid and reference plane commands (`grid.create`, `grid.rename`, `grid.move`, `grid.reshape`, `grid.delete`, `plane.create`, `plane.rename`, `plane.move`, `plane.delete`), undo and redo, folders, packages, bridges, links, hubs, projects and teams, a project's number and bin, and models renamed and put in their team's bin | [shapes.rs](../crates/construct-api/tests/shapes.rs), [parameters.rs](../crates/construct-api/tests/parameters.rs), [formulas.rs](../crates/construct-api/tests/formulas.rs), [grids.rs](../crates/construct-api/tests/grids.rs), [undo.rs](../crates/construct-api/tests/undo.rs), [levels.rs](../crates/construct-api/tests/levels.rs), [walls.rs](../crates/construct-api/tests/walls.rs), [views.rs](../crates/construct-api/tests/views.rs), [model_bin.rs](../crates/construct-api/tests/model_bin.rs), [directory.rs](tests/directory.rs) |
| [`construct-shapes`](../crates/construct-shapes) | The geometry for the browser | Unit tests, and every browser's checkpoints |
| [`shapes-kernel`](shapes-kernel) | The geometry kernel's builder for the browser, for a document on the kernel; its own workspace, since it links solidcore | [package.rs](shapes-kernel/tests/package.rs), [same_bytes.mjs](tests/browser/same_bytes.mjs), and every browser's checkpoints |
| [`construct-workshop`](../crates/construct-workshop) | Workshop's parts, built by the geometry kernel, for the browser; this server serves its page at `/workshop/` | [kernel.rs](../crates/construct-workshop/tests/kernel.rs) |
| [app](../app) | The browser app on the demo's layout | [Real browsers](tests/browser) |
| This folder | The web layer, the live channel, seed data, deployment | [Rules in-memory](tests/service.rs), [projects and models](tests/projects_and_models.rs), [the swap](tests/swap.rs), [the checklist](tests/checklist.rs) |

| Outside program | What it is | Licence |
| --- | --- | --- |
| TiKV 8.5.8 | The database (Rust; RocksDB inside) | Apache-2.0 |
| PD 8.5.8 | TiKV's coordinator (Go) | Apache-2.0 |
| RustFS 1.0.4 | The file store, speaking S3 | Apache-2.0 |
| Caddy, on the server | https, with free certificates | Apache-2.0 |

The stored format is published and read forever: the [kit's](../../kit/crates/kit-store/FORMAT.md) and [Construct's](../crates/construct-model/FORMAT.md).

### The example data

Hubs Company 1, 2 and 3. Anna, Ben and Cara are home in Company 1, Dan in Company 2, Eve in Company 3; Dan and Eve are external users of Company 1. Example model 1 has Anna and Ben, with Dan external; Riverside Flats has Cara, with Eve external. Company 2 holds the bridged side of Example model 1 for Dan's Structure team. Company 1 and 2 permit bridges with each other; Company 3 doesn't, so a bridge there is refused.

Sign-in is one path: OpenID Connect. Tests talk to a [stand-in provider](tests/support/mock_oidc.rs), which nothing but a test can reach; the server talks to Google. There's no test back door in the server. There is no sign-up: `STACK_PEOPLE` says which Google accounts sign in as which person.

## Running it

TiKV needs Linux: use WSL or any Linux machine, with Rust and a C compiler. Nothing needs root, unless your limit on open files is under TiKV's 123,880, which `stack-up.sh` checks.

```bash
cd projects/spare-construct/server
cargo test                          # everything that needs no database
bash scripts/install-binaries.sh    # TiKV, PD and RustFS into ~/spare-stack
bash scripts/run-checklist.sh       # wipes local test data, then promises, load, checklist, restore
```

`STACK_NODES=3 STACK_PD=127.0.0.1:2379,127.0.0.1:2389,127.0.0.1:2399 bash scripts/run-checklist.sh` runs the same on three copies of PD and TiKV, and kills one TiKV mid-edit.

To use the page, run `bash scripts/run-browser-test.sh`, open <http://localhost:8080/auth/login> and pick a person. To be two people at once, use two browser profiles. The seed keeps no administrator: after it, the script makes Ada (`ada@example.test`) one with `spare-server account add`, as an office install makes its first ([scripts/browser-administrator.sh](scripts/browser-administrator.sh)).

On one computer, or in an office with no internet, the server needs no store cluster and runs anywhere Rust does: `STACK_LOCAL_STORE=<file>` keeps everything, files included, in that one file ([the local store](../../kit/services/store-local)), and `pd` and `files_url` go unused. Keep that file on the server's own disk, never on a network drive: the file's lock and the wait for the disk that keep it whole are only as good as the drive keeps them. `spare-server seed`, then `spare-server serve`, each with that setting. One program has the file open at a time, so with a local store every other command (`backup`, `restore`, `digest`, `verify`, `regenerate`, `collect`, `report` and `seed`) needs the server stopped first: while it runs they are refused with "... is open in another program" ([the test](tests/local_store.rs)). Backups still go where `STACK_BACKUP_URL` says, best a `file:///` folder on another disk. Without the setting nothing changes: the shared store is the default, and its commands run beside a running server.

With no internet there is no outside sign-in either, so an office's server keeps its accounts itself: `STACK_SIGN_IN=password` gives it its own sign-in page at `/auth/login` (an email address and a password; it asks no one outside anything) and keeps each password only as an Argon2id hash, outside every log. With the server stopped, `spare-server account add <address> --name <name> --role administrator` makes the first administrator, asking for the password at the terminal without showing it, or reading the first line of standard input when it is piped in, never the command line; `account password <address>`, `account role <address> <administrator|member>`, `account off <address>` and `account list` do the rest, and a signed-in administrator does the same from the page's Office tab (`/api/accounts`), where they also add hubs, projects and teams and put people in them (`/api/directory`; [the test](tests/administration.rs)); a person changes their own password under Your account. Ten tries from one computer at any addresses, then six a minute; five from one computer at an address, then one a minute; ten at an address from every computer together, then ten a minute, more than one computer can make, so one computer can't lock anyone out. A computer is its address, an IPv6 one its /64; behind the proxy the server trusts (`STACK_TRUSTED_PROXIES`, the shipped layout's own Caddy on 127.0.0.1 unless named), the last address its `X-Forwarded-For` names. A common or easily guessed password is refused, and so is any request about accounts that another site's page sent: with `STACK_PUBLIC_URL` named, any page but that address's. The store's file is its owner's alone. Not yet: https on the office's network, so a password crosses it as the page does ([the test](tests/local_accounts.rs); the decisions in note [CON-A23-F2-P1-office-server](../notes/CON-A23-F2-P1-office-server.md)).

Projects and models start in the page, with nothing seeded: an administrator makes a project in a hub, with its number and a first team she joins, renames and renumbers it, and puts it in the bin and back (`/api/projects`); a team's member makes a model in its WIP folder from a starter template ([library/templates](../library/templates), `/api/templates`), renames it, and puts it in the team's bin and back (`/api/projects/<project>/teams/<team>/models`, `/api/projects/<project>/models/<model>/rename`, `/delete`, `/restore`). Every open page is told at once: the project's socket says `folders`, and `/ws/directory` says `directory`, and the page reads again what it may see ([the test](tests/projects_and_models.rs); the decisions in note [CON-A26-F2-P1-new-project-and-model](../notes/CON-A26-F2-P1-new-project-and-model.md)).

`spare-server backup <name>` writes every key and file to `STACK_BACKUP_URL`, and `spare-server restore <name>` reads them back: every file first, then the rows, the order the server keeps everywhere (a file, then the row naming it). So a restore stopped at any point, killed or failed, leaves no row naming a file the store does not have: run it again and it finishes what the first began, putting only what is missing. It restores into a store that holds nothing, or only part of that same backup; a store holding anything else, even one key or file the backup does not hold or holds with other bytes, is refused before anything is written, and so is a backup that doesn't match its manifest, as every file the store lacks is read from the backup and checked before the first is put. Files count: a store whose rows were lost usually still holds its files, some newer than the backup, so empty the files too before restoring into it (the bucket `STACK_FILES_URL` names; a local store keeps its files in its one file, so start from a new file), or the restore refuses it, naming a file the backup does not hold. Part of the same backup is all a restore can tell from the store: run again over a finished restore whose store has since lost keys or files to other work, and gained or changed nothing, it takes the store for part of the backup and puts them back. A restore never overwrites a key or file written beside it with other bytes, even with a server running beside it, as the shared store's commands can: each commit of rows first reads, in its own transaction, the keys it writes and writes only those the store lacks, so a key written meanwhile with other bytes stops the restore and one written after that read makes the commit conflict, but a key the store lacked at the restore's first read, written and taken away again before its commit, is put back; each file is read just before it is put and put only if the store lacks it, so one written meanwhile with other bytes stops the restore (files have no transactions, but the server names its files by their content, so one written between that read and the put holds the backup's bytes); and before it says it is done it reads the whole store again and fails unless the store is the backup byte for byte, naming what changed, a file the backup lacks as "the store holds the file `<path>`, which the backup does not". What was written beside it is kept, and a restore run again over that store is refused, unless all that changed was taken away, which it puts back. [The test](tests/restore.rs) kills a restore after every write on the test store, the local store and TiKV, and lands a write beside one on the test store and the local store, not on TiKV.

The real-browser test runs from any machine with Node and Edge or Chrome:

```bash
cd projects/spare-construct/server/tests/browser
npm ci
node two_browsers.mjs
```

The test is [helpers.mjs](tests/browser/helpers.mjs), the helpers every section shares, and one file a section in [tests/browser/sections](tests/browser/sections), run in the order of their names as one module, so a section uses what a section before it declared ([parts.mjs](tests/browser/parts.mjs) says how; `node split.mjs --list` lists them). A new section is a new file there and nothing else is edited: named to sort after the section it follows (`0740-<words>.mjs` after `0730-...`; letters for one between two, `0430a-...`), it starts with its heading, `console.log('\n   <label>');`, then its `// Covers:` lines. `START_AT=<label words> ONLY=1` runs one section on a saved state ([sections.mjs](tests/browser/sections.mjs)), and a failure names the section's file and line.

To move your section, on a branch that changed the old one-file `two_browsers.mjs`: merge main in, and while the merge stops on `two_browsers.mjs`, run `node split.mjs --move` in `tests/browser`. It puts each section your branch added into its own file, writes each one it changed into its file, and puts main's `two_browsers.mjs` back; then `git add sections two_browsers.mjs` and finish the merge. A section main changed too, a section your branch moved (its place among the others changed, with its text changed or not), or a change to the prelude (now `helpers.mjs`), it names, and writes nothing: make that change by hand. Only section files go in `sections/` (a file that is not one, or a folder, is refused by name, never skipped), and `two_browsers.sections.mjs`, which a run writes beside the test and removes when it ends, is ignored by git.

The kit's and Construct's crates are tested from the repository root: `cargo test -p kit-core -p kit-ops -p kit-store -p kit-sync`, and `cargo test -p construct-model -p construct-regen -p construct-shapes -p construct-api --all-features`. The kit's services are their own workspace, `projects/kit/services`.

After changing what the geometry builds, run `bash scripts/build-shapes.sh` and commit `app/pkg`. It needs the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` 0.2.118.

The kernel's package is not committed: it is about 29 MB (7.2 MB gzipped), and only a server built with the `kernel` feature serves it, from `app/pkg-kernel` or the folder `STACK_SHAPES_KERNEL` names, read when the page asks. Build it with `bash scripts/build-shapes-kernel.sh` (the same tools; a few minutes). To see it give the server's bytes, without a browser:

```bash
cd shapes-kernel
cargo run --release --example answers -- tests/cases.json > /tmp/native-answers.txt
node ../tests/browser/same_bytes.mjs /tmp/native-answers.txt
```

To run the checklist and the browser test on the kernel, build the package, then set `STACK_GEOMETRY=kernel` for `run-checklist.sh`, `run-browser-test.sh` and `two_browsers.mjs`: the scripts then build the server with its `kernel` feature.

Run `cargo fmt` here, never `cargo fmt --all`: it follows the path dependencies back into the root workspace and reformats every other project.

## Acceptance checklist

This is the owner's test of the whole stack, and it stays the test as the stack grows. Last run on 31 October 2026, in release builds, on a 12-core Linux machine with TiKV sized for the free server. [tests/checklist.rs](tests/checklist.rs) runs it against the real programs, and [tests/browser](tests/browser) runs it again in real Edge browsers with real mouse drags, on the demo page.

| # | Check | Result |
| --- | --- | --- |
| 1 | Anna logs in and lands in Company 1 | Passes. Someone not on the server is refused, and nothing opens without signing in |
| 2 | Dan switches between Company 2 and Company 1 | Passes. Each hub shows only the projects he is on |
| 3 | Two browsers editing Example model 1 each see the other's edit in under 200 ms | Passes. Real browsers: median 24 ms, worst 67 ms. Test clients, 200 edits each way: median 22 ms, worst 130 ms |
| 4 | Dan can't see the Architecture team's WIP; Arch v12 can be shared, bridged and consumed | Passes. A bridge to Company 3 is refused because only one hub permits it. What Dan consumes has the same hash as what Anna shared |
| 5 | Killing and restarting the server mid-edit loses nothing | Passes. 400 edits through 2 hard kills: exactly 400 log entries, and the log replays to exactly what is stored. The real page reconnects by itself mid-drag |
| 6 | A backup restores | Passes. After wiping TiKV and RustFS, every key and file came back byte for byte, the logs replay, and work carries on |

Shapes run through all of it. Every `verify` above also rebuilds each stored shape from its recipe and compares the bytes. In real browsers, every body built on the page matched the server's checkpoint, and a browser that can't load the geometry still draws the stored shapes and sends no edits.

### In CI, with TiKV's data on a RAM disk

CI's checklist job runs every step above, and the browser test, with TiKV's data on a RAM disk (`STACK_TIKV_RAMDISK=<folder>` does the same locally). Its limits of 200 ms an edit and 300 ms between two browsers then measure the server and the store, Raft writes included, without the time the runner's disk takes to sync TiKV's Raft log. That disk is shared with other jobs, and now and then one sync takes most of a second: every edit committing then waits for it, and no limit can be held to it (issue [#886](https://github.com/spareware-co-op/spareware/issues/886)). What CI no longer measures is a real disk's sync time; a run as above, on a disk, still includes it.

Each run ends by printing, and each wipe of the stack starts by printing, from TiKV's own metrics, how many Raft log syncs and writes waiting on them took over 0.1, 0.25 and 0.5 s ([scripts/store-sync-times.sh](scripts/store-sync-times.sh)). A slow edit beside slow syncs waited for the disk, not the server.

### Moving to three machines, by settings alone

The whole checklist passes on three copies of PD and TiKV, with three copies of every write, changing only `STACK_NODES`, `STACK_PD` and the replica count. Every Raft leader is first moved onto one TiKV, the worst one to lose, which is then killed with 175 of the 400 edits still to come. Nothing is lost, and the run takes 13 s instead of 1.6 s while the other two elect new leaders. A server restarted just as that TiKV dies was back in 8 to 14 s.

### Load on the direct TiKV route

Each writer sends an edit and waits for it to be confirmed, as a busy browser does. These run the orderer directly on TiKV, with no web server and no regeneration, which runs after each commit and holds nothing up. Every edit is checked afterwards: none lost, none doubled. Through the real server, with regeneration keeping up behind them, eight tabs on two servers reach 85 edits/s on one node and 58 on three.

| Run | One node | Three nodes |
| --- | --- | --- |
| 1 project, 8 writers, 1 server | 225 edits/s, 99% in 42 ms | 177 edits/s, 99% in 58 ms |
| 1 project, 8 writers, 2 servers | 125 edits/s, 99% in 409 ms, worst 4.9 s | 94 edits/s, 99% in 1,356 ms, worst 5.4 s |
| 8 projects, 8 writers, 1 server | 286 edits/s, 99% in 37 ms | 130 edits/s, 99% in 202 ms |
| 32 projects, 64 writers, 2 servers | 528 edits/s, 99% in 168 ms | 422 edits/s, 99% in 200 ms |

What these say:

- **One project takes about 200 edits a second on one server,** with every edit confirmed in under 100 ms. That is far above what a model's team produces.
- **The figures move a good deal between runs.** The machine is shared, and TiKV here is capped at the free server's two cores' worth of threads. Treat them as a floor, not a measurement of TiKV.
- **Avoid two servers writing one project.** They fight over its `head` key, and the slowest edits take seconds. Nothing is lost, but it isn't good enough. Before running several web servers for real, each project needs pinning to one server (note K08, open risks). One server is unaffected.

### Not run yet

- **The Oracle server itself,** which needs the owner's account. CI runs the checklist and the install script on fresh ARM Ubuntu machines instead.
- **Real Google sign-in past the redirect,** which needs a Google client. Discovery and the redirect work against Google over real TLS; the rest of the path runs against the stand-in, which signs real tokens.
- **Latency across the internet.** The 200 ms above is on one machine. Over a network, add the round trip.

## Licences

Every dependency is pinned, in [Cargo.toml](Cargo.toml), [Cargo.lock](Cargo.lock) and [tests/browser/package-lock.json](tests/browser/package-lock.json). The kit's and Construct's crates are pinned by the root Cargo.lock. `cargo deny check licenses` enforces [deny.toml](deny.toml) in CI.

| Direct dependency | Used for | Licence |
| --- | --- | --- |
| axum, axum-extra | Web server | MIT |
| openidconnect | Google sign-in | MIT |
| argon2, governor, zxcvbn | An office server's passwords: the slow salted hash, rationing tries, refusing common passwords | MIT OR Apache-2.0; governor and zxcvbn MIT |
| rpassword | The `account` command reads a password typed at the terminal without showing it | Apache-2.0 |
| client-ip | Which computer a sign-in came from, through the proxy the server trusts: the last address its `X-Forwarded-For` names | MIT |
| url | A web address's origin, to tell the pages of the address people type from another site's | MIT OR Apache-2.0 |
| cedar-policy | Access checks | Apache-2.0 |
| tikv-client | TiKV | Apache-2.0 |
| object_store | Files on RustFS, S3 or Google Cloud Storage | MIT OR Apache-2.0 |
| tokio, tracing, tracing-subscriber | Async runtime, logs | MIT |
| base64, clap, flate2, futures, hex, rand, reqwest, serde, serde_json, sha2, thiserror, time, url | Everyday building blocks | MIT OR Apache-2.0 |
| bolero (tests only) | Fuzzing | MIT |
| chrono, rsa, tokio-tungstenite (tests only) | The stand-in sign-in and test clients | MIT OR Apache-2.0; tokio-tungstenite MIT |
| playwright-core (tests only) | Drives real browsers | Apache-2.0 |
| wasm-bindgen | The geometry in the browser | MIT OR Apache-2.0 |
| three.js 0.170.0, from a pinned CDN address, only when the 3D view opens | Draws the shapes | MIT |

No GPL, AGPL or LGPL code. Two licences outside the plain list are allowed, both permissive and both impossible to avoid in Rust:

- **Unicode-3.0:** Unicode's data licence, on `unicode-ident` (needed by every Rust macro) and the `icu_*` crates behind web addresses.
- **Apache-2.0 WITH LLVM-exception:** Apache-2.0 plus a wider permission, on one build tool (`ar_archive_writer`, under Cedar).
