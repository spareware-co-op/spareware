// Which of the workflow's Rust steps a change runs, and on which crates: the job `rust-plan` of
// construct-server.yml (issue #1491). A pull request runs the clippy and tests of the crates its
// change reaches, never every crate's again for what main has already tested; a push to main runs
// every crate's.
//
//   node rust_targets.mjs (--base <commit> --head <commit> | --changed <file> | --everything <why>)
//                         --metadata <file> [--summary <file>]
//     --base, --head  the change is what `head` adds to `base` (on a pull request, its merge commit
//                     against the commit of the branch it lands on), as `git diff -z` names it
//     --changed       or the paths the change touches, from the repository's root, NUL between them
//     --everything    or every step on all its crates, for the reason given (a push to main)
//     --metadata      cargo metadata of each workspace select.mjs's MANIFESTS names, one a line
//                     (`node select.mjs --write-metadata <file>` writes it)
//     --summary       a file to add the plan to, in Markdown (the job's summary)
// It prints, for $GITHUB_OUTPUT, `everything=true|false` and a line a step of STEPS,
// `<step>=<crate> <crate> ...`: the crates of that step the change reaches, sorted (none: the step
// does not run). On stderr it says why each crate was chosen.
//
// A change reaches a crate when it changes
//   - a file in the crate's folder (the deepest crate folder holding it): its code, tests, data or
//     manifest;
//   - a file the crate compiles in, from any of its sources, tests too: include_str!,
//     include_bytes!, include!, include_dir!, or a module's #[path], with every file in the folder
//     of the file a #[path] names and what those compile in (compiledIn);
//   - a file the crate's code or tests read as they run from outside its folder, or a script the
//     workflow runs its tests with (READS);
//   - a clippy, rustfmt or toolchain setting in a folder that holds it (CONFIG); or
//   - a crate it depends on, at any depth (a dependency or a build-dependency, from cargo metadata:
//     select.mjs's dependents).
// A crate whose tests use a reached crate (a dev-dependency) has its tests run too; the crates that
// depend on it are not reached through it, since nothing they build links its tests. A crate of a
// step that switches on a feature of a crate the step's build compiles, which the chosen crates may
// leave off, joins them (featureJoiners; in a step built with --all-features, ALL_FEATURES, its own
// features too), so no crate is built with fewer features than when every crate of the step was
// built together.
//
// Every step runs on all its crates (`everything`) when the change touches what every crate is built
// with (SHARED: a workspace's manifest or lock, the toolchain, a cargo setting, this workflow, this
// plan's own code; and every build script), names a path the plan cannot read (placeable), or touches
// a file in the workflow's paths that nothing above claims: code no crate claims runs everything,
// never nothing. Markdown in no crate's folder, the notes, and the browser test's own files other than
// Rust (NOT_RUST) reach no crate.
//
// Packages: picomatch (MIT) matches the globs, as in select.mjs (package.json pins it).
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import picomatch from 'picomatch';
import { CONSTRUCT, MANIFESTS, WORKFLOW, cratesFromMetadata, dependents, includedFiles, workflowPaths } from './select.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');
export const BROWSER = `${CONSTRUCT}server/tests/browser/`;

// The workflow's Rust steps, by the name of the plan's output each reads, and which crates each
// builds or tests (a test on a crate: its name and its folder from the repository's root). A step
// runs on those of its crates the change reaches.
export const STEPS = {
  // The job `crates`: Clippy on each, its tests (but construct-transport's), Workshop's release
  // assembly (construct-workshop), the browser's builds (construct-shapes, construct-wasm,
  // construct-workshop).
  construct: (c) => c.dir.startsWith(`${CONSTRUCT}crates/`),
  // The job `transport`: Transport's core against the prototype's answers.
  transport: (c) => c.name === 'construct-transport',
  // The server: its clippy and tests that need no database (the job `checklist`), the same with the
  // kernel feature (the job `kernel`), and the checklist against the database on each engine.
  server: (c) => c.name === 'spare-server',
  // The kit's services: their clippy and tests that need no database (the job `checklist`).
  services: (c) => c.dir.startsWith('projects/kit/services/'),
  // The store's promises and load test against the database (in the checklist steps).
  store: (c) => c.name === 'kit-store-tikv',
  // The kernel's package for the browser: built, its clippy and tests natively, and the same bytes
  // from both builds (the job `checklist-kernel`).
  'shapes-kernel': (c) => c.name === 'construct-shapes-kernel',
  // solidcore checked for the browser's target (the job `kernel-browser`).
  solidcore: (c) => c.name === 'geom-solidcore',
};

// What every crate is built with, and this plan itself: a change to one runs every step on all its
// crates. Globs from the repository's root. (Build scripts are found from cargo metadata.)
export const SHARED = [
  ...MANIFESTS,
  ...MANIFESTS.map((m) => m.replace(/Cargo\.toml$/, 'Cargo.lock')),
  'rust-toolchain.toml',
  '**/.cargo/config',
  '**/.cargo/config.toml',
  WORKFLOW,
  `${BROWSER}rust_targets.mjs`,
  `${BROWSER}select.mjs`,
  `${BROWSER}package.json`,
  `${BROWSER}package-lock.json`,
];

// The settings clippy, rustfmt and rustup look for from a crate's folder up: a change to one reaches
// every crate under its folder (the one at the root is SHARED).
export const CONFIG = /(^|\/)(\.?clippy\.toml|\.?rustfmt\.toml|rust-toolchain(\.toml)?)$/;

// Files no Rust code builds with or reads: a change to one reaches no crate, unless a row of READS
// or a crate's sources (compiledIn) name it. Globs from the repository's root. Markdown in no crate's
// folder counts here too (see plan); Markdown in a crate's folder reaches the crate. A Rust file is
// never one of these.
export const NOT_RUST = [
  `${CONSTRUCT}notes/**`,
  // The two-browser test and the Node tools beside it (a Rust source that names a file here is in a
  // crate a row of READS says reads it: a test of the plan checks it).
  `${BROWSER}**`,
];

// What Rust code reads from outside its own crate's folder as it builds or runs, and the scripts the
// workflow runs a crate's tests with: a change to a path here (a file, or a folder ending in '/')
// reaches the crate holding `by`, or the crate named `crate`. Every path outside its folder a Rust
// source names (unreadOutside) must be under a row whose `by` is that source, or the plan's tests
// fail naming it.
export const READS = [
  // Transport's truth tests, recorded from the prototype.
  { by: `${CONSTRUCT}crates/construct-api/tests/support/mod.rs`, reads: ['tools/transport-truth/'] },
  { by: `${CONSTRUCT}crates/construct-cli/tests/cli.rs`, reads: ['tools/transport-truth/'] },
  { by: `${CONSTRUCT}crates/construct-cli/tests/mcp.rs`, reads: ['tools/transport-truth/'] },
  { by: `${CONSTRUCT}crates/construct-transport/tests/support/mod.rs`, reads: ['tools/transport-truth/'] },
  // Every family of the content library, named by a macro (include_str!(concat!(...))).
  { by: `${CONSTRUCT}crates/construct-families/tests/content_library.rs`, reads: [`${CONSTRUCT}library/`] },
  // The page's and the demo's files, and the vendored libraries with their sums.
  { by: `${CONSTRUCT}server/tests/hosting.rs`, reads: [`${CONSTRUCT}app/`, `${CONSTRUCT}demo/`, 'design/vendor/'] },
  // The starter templates' files, which the template tests list to know what the server should.
  { by: `${CONSTRUCT}server/src/templates.rs`, reads: [`${CONSTRUCT}library/templates/`] },
  { by: `${CONSTRUCT}server/tests/projects_and_models.rs`, reads: [`${CONSTRUCT}library/templates/`] },
  // The page's files, and the sources it holds the page's swaps to.
  {
    by: `${CONSTRUCT}server/tests/swap.rs`,
    reads: [`${CONSTRUCT}app/`, `${CONSTRUCT}crates/construct-api/src/cloud/`, `${CONSTRUCT}crates/construct-model/src/`],
  },
  // The folders the server compiles in (src/http.rs), which its build script watches.
  { by: `${CONSTRUCT}server/build.rs`, reads: [`${CONSTRUCT}app/core/`, `${CONSTRUCT}app/tools/`, 'design/vendor/'] },
  // The kernel's package for the browser, which the server serves: built by
  // scripts/build-shapes-kernel.sh, never committed (`built`).
  { by: `${CONSTRUCT}server/src/settings.rs`, reads: [`${CONSTRUCT}app/pkg-kernel/`], built: [`${CONSTRUCT}app/pkg-kernel/`] },
  // The interim register, and every file its Construct rows name (each must hold the test it names).
  { by: `${CONSTRUCT}server/tests/kernel.rs`, reads: [], register: 'projects/engines/geometry/geom-solidcore/tests/interim.json' },
  // The scripts and settings the store's promises and load test run with against the database
  // (scripts/run-checklist.sh, from the checklist steps).
  { crate: 'kit-store-tikv', reads: [`${CONSTRUCT}server/scripts/`, `${CONSTRUCT}server/config/`] },
  // What builds the kernel's package for the browser, and what holds it to the native build.
  { crate: 'construct-shapes-kernel', reads: [`${CONSTRUCT}server/scripts/build-shapes-kernel.sh`, `${BROWSER}same_bytes.mjs`] },
];

// Rust sources outsideNames finds something in that read nothing outside their crate, each with why.
export const NOT_READS = [
  { file: 'projects/kit/crates/kit-core/src/id.rs', why: 'its tests hold ".." among the ids it refuses; it reads no file' },
];

const holdingOf = (crates) => (file) =>
  crates.filter((c) => file.startsWith(c.dir)).sort((a, b) => b.dir.length - a.dir.length)[0];
const addTo = (map, key, value) => {
  if (!map[key]) map[key] = [];
  if (!map[key].includes(value)) map[key].push(value);
};
const norm = (p) => path.posix.normalize(p);

// What each crate compiles in, read from every .rs file in its folder, its tests' too: the files of
// include_str! and include_bytes! (select.mjs's includedFiles), a code file (include!), a folder
// (include_dir!, from the crate's folder) and a module's file (#[path], from the folder of the file
// naming it). The folder of a #[path]'s file is the crate's too, and every .rs file in it is read the
// same way (its modules, what it compiles in, the #[path]s it names), for the crate holding the
// #[path]. As { files: { file: [crate folder] }, folders: [{ at: 'folder/', dir: crate folder }] },
// from the repository's root.
export function compiledIn(crates, list, readText) {
  const files = includedFiles(crates, list, readText, { tests: true });
  const folders = [];
  const followed = new Set();
  const queue = [];
  // One .rs file read for the crate `dir`; `own`: in the crate's folder, whose include_str! and
  // include_bytes! includedFiles has read.
  const scan = (file, dir, own) => {
    const text = readText(file);
    if (typeof text !== 'string') return;
    const from = path.posix.dirname(file);
    if (!own) {
      for (const m of text.matchAll(/include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)/g)) addTo(files, norm(`${from}/${m[1]}`), dir);
    }
    for (const m of text.matchAll(/(?<![\w])include!\(\s*"([^"]+)"\s*\)/g)) addTo(files, norm(`${from}/${m[1]}`), dir);
    for (const m of text.matchAll(/include_dir!\(\s*"\$CARGO_MANIFEST_DIR\/([^"]+)"\s*\)/g)) {
      folders.push({ at: `${norm(`${dir}${m[1]}`).replace(/\/$/, '')}/`, dir });
    }
    for (const m of text.matchAll(/#\[path\s*=\s*"([^"]+)"\s*\]/g)) {
      const target = norm(`${from}/${m[1]}`);
      addTo(files, target, dir);
      const folder = `${path.posix.dirname(target)}/`;
      if (!followed.has(`${dir}\n${folder}`)) {
        followed.add(`${dir}\n${folder}`);
        folders.push({ at: folder, dir });
        queue.push([folder, dir]);
      }
    }
  };
  for (const c of crates) for (const file of list(c.dir)) if (file.endsWith('.rs')) scan(file, c.dir, true);
  const read = new Set();
  while (queue.length) {
    const [folder, dir] = queue.shift();
    for (const file of list(folder)) {
      if (!file.endsWith('.rs') || read.has(`${dir}\n${file}`)) continue;
      read.add(`${dir}\n${file}`);
      scan(file, dir, false);
    }
  }
  return { files, folders };
}

// READS as [{ at, dir, by }]: each path read (`at`, a file or a folder ending in '/'), and the crate
// folder it reaches (the crate holding `by`, or the crate named). A row with `register` reads that
// interim register and every file its Construct rows name.
export function readsOf(crates, readText, rows = READS) {
  const holding = holdingOf(crates);
  const out = [];
  for (const row of rows) {
    const crate = row.by ? holding(row.by) : crates.find((c) => c.name === row.crate);
    if (!crate) throw new Error(`FAILED: READS names ${row.by ?? row.crate}, which is in no crate of the metadata`);
    const at = [...row.reads];
    if (row.register) {
      const programs = JSON.parse(readText(row.register)).programs;
      if (!Array.isArray(programs)) throw new Error(`FAILED: ${row.register} has no list of programs`);
      at.push(row.register);
      for (const p of programs.filter((r) => r.program === 'spare-construct')) {
        if (typeof p.pinned_by?.file !== 'string') throw new Error(`FAILED: a Construct row of ${row.register} names no file`);
        at.push(p.pinned_by.file);
      }
    }
    for (const a of at) out.push({ at: a, dir: crate.dir, by: row.by ?? row.crate });
  }
  return out;
}

// Environment variables whose paths are cargo's own: the crate's folder, its build output and test
// scratch folder, and its package's facts.
const CARGO_ENV = /^(CARGO_MANIFEST_DIR|OUT_DIR|CARGO_TARGET_TMPDIR|CARGO_PKG_\w+|CARGO_BIN_EXE_[\w-]+|CARGO_CRATE_NAME)$/;
const PATH_METHODS = 'exists|is_file|is_dir|parent|file_name|extension|canonicalize|with_extension|display|to_path_buf|read_dir';

// The places in a Rust source that name a path outside its own folder, besides what compiledIn
// follows: a `..` step in a string ("../x", "x/../y", "..") that is not the path of include_str!,
// include_bytes!, include!, include_dir! or #[path], on a line that is not a comment; a step up from
// CARGO_MANIFEST_DIR by parent() or ancestors(); and, as marks, current_dir(), a path's pop(), and a
// path from an environment variable that is not one of cargo's own. The plan's tests hold each to a
// row of READS (unreadOutside).
export function outsideNames(text) {
  const found = new Set();
  for (const m of text.matchAll(/(?<=["/])\.\.(?=["/])/g)) {
    const lineStart = text.lastIndexOf('\n', m.index) + 1;
    const line = text.slice(lineStart, m.index);
    if (/^\s*\/\//.test(line)) continue;
    const quote = line.lastIndexOf('"');
    const before = text.slice(Math.max(lineStart - 200, 0), lineStart + Math.max(quote, 0));
    if (/(?:include_(?:str|bytes|dir)!|(?<![\w])include!)\(\s*$|#\[path\s*=\s*$/.test(before)) continue;
    const end = text.indexOf('\n', m.index);
    found.add(text.slice(lineStart, end < 0 ? undefined : end).trim());
  }
  if (/CARGO_MANIFEST_DIR/.test(text) && /\.(?:parent|ancestors)\(\)/.test(text)) found.add('CARGO_MANIFEST_DIR with parent() or ancestors()');
  for (const mark of marksOf(text)) found.add(mark);
  return [...found];
}

// current_dir(), a path's pop() and a path from the environment: places whose paths the plan cannot
// follow, so a source with one must be a row of READS.
function marksOf(text) {
  const marks = new Set();
  const lines = text.split('\n').filter((l) => !/^\s*\/\//.test(l));
  for (const line of lines) {
    if (/\bcurrent_dir\(\s*\)/.test(line)) marks.add('current_dir()');
    for (const m of line.matchAll(/\b(?:std::)?env::var(?:_os)?\(\s*"?([\w-]+)"?\s*\)|\b(?:option_)?env!\(\s*"([\w-]+)"\s*\)/g)) {
      const name = m[1] ?? m[2];
      if (CARGO_ENV.test(name)) continue;
      if (/\b(?:PathBuf|Path)::|\.join\(|\blet\s+(?:mut\s+)?\w*(?:dir|path|folder|root|file)\w*\b/i.test(line)) {
        marks.add(`a path from the environment (${name})`);
      }
    }
    for (const m of line.matchAll(/\b(\w+)\.pop\(\)/g)) {
      const id = m[1];
      const used = new RegExp(
        `\\b${id}\\.(?:${PATH_METHODS})\\(|\\b${id}\\s*:\\s*&?(?:mut\\s+)?PathBuf\\b|\\blet\\s+(?:mut\\s+)?${id}\\s*(?::\\s*PathBuf\\s*)?=\\s*(?:std::path::)?(?:PathBuf|Path)::|read_dir\\(\\s*&?${id}\\b`,
      );
      if (used.test(text)) marks.add(`a path's pop() (${id})`);
    }
  }
  return [...marks];
}

// The paths outside its crate's folder a Rust source names, from the repository's root: `paths`, the
// files and folders a `..` step leads to (from the file's folder in include_str! and the like, from
// the crate's folder otherwise); `roots`, the folders above the crate a `..` step leads to (the source
// reads below them, by the paths it names from there); `anyRoot`, a step up from CARGO_MANIFEST_DIR
// by parent() or ancestors() (a root at any depth); and `marks` (marksOf).
export function outsidePaths(file, crateDir, text) {
  const paths = new Set();
  const roots = new Set();
  for (const m of text.matchAll(/(?<=["/])\.\.(?=["/])/g)) {
    const lineStart = text.lastIndexOf('\n', m.index) + 1;
    const lineEnd = text.indexOf('\n', m.index);
    const line = text.slice(lineStart, lineEnd < 0 ? undefined : lineEnd);
    if (/^\s*\/\//.test(line)) continue;
    const quote = text.slice(lineStart, m.index).lastIndexOf('"');
    const before = text.slice(Math.max(lineStart - 200, 0), lineStart + Math.max(quote, 0));
    if (/(?:include_(?:str|bytes|dir)!|(?<![\w])include!)\(\s*$|#\[path\s*=\s*$/.test(before)) continue;
    // The path in the string: the run of path characters around the step.
    const at = m.index - lineStart;
    let start = at;
    while (start > 0 && /[\w./@+-]/.test(line[start - 1])) start -= 1;
    let end = at;
    while (end < line.length && /[\w./@+-]/.test(line[end])) end += 1;
    const step = line.slice(start, end).replace(/^\/+/, '');
    const fromFile = /include_(?:str|bytes)!|(?<![\w])include!/.test(before.slice(-120));
    const at2 = norm(`${fromFile ? `${path.posix.dirname(file)}/` : crateDir}${step}`).replace(/\/$/, '');
    if (at2 === '..' || at2.startsWith('../')) continue; // above the repository: not one of its files
    if (`${at2}/`.startsWith(crateDir)) continue;
    if (at2 === '.' || crateDir.startsWith(`${at2}/`)) roots.add(at2 === '.' ? '' : `${at2}/`);
    else paths.add(at2);
  }
  const anyRoot = /CARGO_MANIFEST_DIR/.test(text) && /\.(?:parent|ancestors)\(\)/.test(text);
  return { paths: [...paths], roots: [...roots], anyRoot, marks: marksOf(text) };
}

// What a Rust source reads outside its crate's folder that no row of READS for it covers: every path
// outsidePaths finds, every path below a root it reads that a string of the source names and that
// exists (`kindOf`, from the repository's root: 'file', 'folder' or nothing), and its marks unless it
// is some row's `by`. [] when all is covered. Not checked: a bare file name (no '/') below a root,
// such as "README.md", which names files in many folders; a bare folder name is checked.
export function unreadOutside(file, crateDir, text, rows, kindOf) {
  const { paths, roots, anyRoot, marks } = outsidePaths(file, crateDir, text);
  const mine = rows.filter((r) => r.by === file).flatMap((r) => [...r.reads, ...(r.register ? [r.register] : [])]);
  const covered = (p) => mine.some((at) => (at.endsWith('/') ? `${p}/`.startsWith(at) : p === at));
  const unread = paths.filter((p) => !covered(p));
  const above = [''];
  for (const part of crateDir.split('/').filter(Boolean).slice(0, -1)) above.push(`${above.at(-1)}${part}/`);
  const bases = anyRoot ? above : roots;
  if (bases.length) {
    const named = new Set();
    for (const line of text.split('\n')) {
      if (/^\s*\/\//.test(line)) continue;
      for (const m of line.matchAll(/"([A-Za-z0-9_][\w.-]*(?:\/[\w.-]+)*)\/?"/g)) named.add(m[1]);
    }
    for (const name of named) {
      for (const base of bases) {
        const p = norm(`${base}${name}`).replace(/\/$/, '');
        if (p.startsWith('..') || `${p}/`.startsWith(crateDir) || crateDir.startsWith(`${p}/`)) continue;
        const kind = kindOf(p);
        if (!kind || (kind !== 'folder' && !name.includes('/'))) continue;
        if (!covered(p)) unread.push(p);
      }
    }
  }
  if (marks.length && !rows.some((r) => r.by === file)) unread.push(...marks);
  return [...new Set(unread)];
}

// The steps whose job builds their crates with --all-features (the crates job's clippy and tests):
// when every crate of such a step was built together, each was built with all its features.
export const ALL_FEATURES = ['construct'];

// The crates of `universe` (a step's crates) that switch on a feature, in a crate the build of
// `chosen` (some of them) may compile, which that build may leave off; until none is left, all of a
// round against the same build. Cargo switches on in each crate only the features the crates of the
// build ask for, so a crate of the step that is not chosen would otherwise no longer switch on what
// it did when every crate of the step was built together. As Map(crate folder => why).
//   - The build may compile the chosen crates, the crates their tests use, and every crate those
//     depend on, optional ones too.
//   - What a crate of the step switches on: what each of its dependencies asks for (any kind;
//     'default' for their default features), the "dep/feature" and "dep?/feature" of its [features]
//     table, the same of the crates outside the step it alone brings into the build (normal and
//     build dependencies; a crate of the step it depends on answers for its own), and, in a step of
//     ALL_FEATURES (`allFeatures`), every feature of its own.
//   - What the build surely switches on (featuresOn) holds a crate back: only that, so a feature
//     the build may or may not switch on still brings the crate in.
export function featureJoiners(chosen, universe, crates, { allFeatures = false } = {}) {
  const byDir = new Map(crates.map((c) => [c.dir, c]));
  const nameOf = (d) => byDir.get(d)?.name ?? d;
  const inStep = new Set(universe.map((c) => c.dir));
  const selected = new Set(chosen);
  const joined = new Map();
  for (let grew = true; grew; ) {
    grew = false;
    const built = new Set();
    const queue = [...selected].flatMap((d) => [d, ...(byDir.get(d)?.devDeps ?? [])]);
    while (queue.length) {
      const d = queue.pop();
      if (built.has(d)) continue;
      built.add(d);
      queue.push(...(byDir.get(d)?.deps ?? []));
    }
    const on = featuresOn(selected, byDir, allFeatures);
    const round = [];
    for (const x of universe) {
      if (selected.has(x.dir)) continue;
      const missing = new Set();
      for (const [y, f, through] of switchesOn(x, byDir, inStep, allFeatures)) {
        if (!built.has(y) || on.get(y)?.has(f)) continue;
        if (f === 'default' && !(byDir.get(y)?.features ?? {}).default?.length) continue;
        const what = f === 'default' ? 'the default features' : `the feature ${f}`;
        const whose = y === x.dir ? (f === 'default' ? 'its own default features' : `its own feature ${f}`) : `${what} of ${nameOf(y)}`;
        missing.add(`${whose}${through === x.dir ? '' : ` (through ${nameOf(through)})`}`);
      }
      if (missing.size) round.push([x.dir, `it switches on ${[...missing].join(', ')}, which the chosen crates' build leaves off`]);
    }
    for (const [dir, why] of round) {
      selected.add(dir);
      joined.set(dir, why);
      grew = true;
    }
  }
  return joined;
}

// The features a build of the chosen crates `selected` surely switches on, as Map(crate folder =>
// Set(feature)): the default features of each chosen crate (all its features with `allFeatures`),
// what each dependency of a crate it surely compiles asks for (a dependency that is not optional, or
// any of a chosen crate built with all its features; a dev-dependency only of a chosen crate), and
// what those features switch on in turn in their crate and, by "dep/feature", in a dependency.
export function featuresOn(selected, byDir, allFeatures = false) {
  const edgesOf = (d) => byDir.get(d)?.edges ?? [];
  const featuresOf = (d) => byDir.get(d)?.features ?? {};
  const active = (d, e) => (e.kind !== 'dev' || selected.has(d)) && (!e.optional || (allFeatures && selected.has(d)));
  const sure = new Set();
  const visit = [...selected];
  while (visit.length) {
    const d = visit.pop();
    if (sure.has(d)) continue;
    sure.add(d);
    for (const e of edgesOf(d)) if (active(d, e)) visit.push(e.dir);
  }
  const on = new Map();
  const queue = [];
  const turnOn = (d, f) => {
    const set = on.get(d) ?? on.set(d, new Set()).get(d);
    if (set.has(f)) return;
    set.add(f);
    queue.push([d, f]);
  };
  for (const d of selected) {
    turnOn(d, 'default');
    if (allFeatures) for (const f of Object.keys(featuresOf(d))) turnOn(d, f);
  }
  for (const d of sure) {
    for (const e of edgesOf(d)) {
      if (!active(d, e)) continue;
      if (e.defaults) turnOn(e.dir, 'default');
      for (const f of e.features) turnOn(e.dir, f);
    }
  }
  while (queue.length) {
    const [d, f] = queue.pop();
    const dirOf = new Map(edgesOf(d).map((e) => [e.name, e.dir]));
    for (const v of featuresOf(d)[f] ?? []) {
      const m = v.match(/^([^/?:]+)\/(.+)$/);
      if (m) {
        if (dirOf.has(m[1])) turnOn(dirOf.get(m[1]), m[2]);
      } else if (!v.startsWith('dep:') && v in featuresOf(d)) turnOn(d, v);
    }
  }
  return on;
}

// [crate folder, feature, the crate asking] for each feature crate `x` of a step (`inStep`) switches
// on (see featureJoiners).
function switchesOn(x, byDir, inStep, allFeatures) {
  const out = [];
  if (allFeatures) for (const f of Object.keys(x.features ?? {})) out.push([x.dir, f, x.dir]);
  const asks = (d, devToo) => {
    const c = byDir.get(d);
    for (const e of c?.edges ?? []) {
      if (e.kind === 'dev' && !devToo) continue;
      if (e.defaults) out.push([e.dir, 'default', d]);
      for (const f of e.features) out.push([e.dir, f, d]);
    }
    const dirOf = new Map((c?.edges ?? []).map((e) => [e.name, e.dir]));
    for (const values of Object.values(c?.features ?? {})) {
      for (const v of values) {
        const m = v.match(/^([^/?:]+)\??\/(.+)$/);
        if (m && dirOf.has(m[1])) out.push([dirOf.get(m[1]), m[2], d]);
      }
    }
  };
  asks(x.dir, true);
  const seen = new Set([x.dir]);
  const queue = [...(x.deps ?? []), ...(x.devDeps ?? [])].filter((d) => !inStep.has(d));
  while (queue.length) {
    const d = queue.pop();
    if (seen.has(d)) continue;
    seen.add(d);
    asks(d, false);
    queue.push(...(byDir.get(d)?.deps ?? []).filter((e) => !inStep.has(e)));
  }
  return out;
}

// Whether the plan can place a path git names: none of a control character, a byte that is not UTF-8
// (read as U+FFFD), an empty step (an absolute path starts with one), a `.` or a `..` step. A path it
// cannot place runs everything.
export function placeable(file) {
  return (
    typeof file === 'string' &&
    file.length > 0 &&
    !/[\u0000-\u001f\u007f\ufffd]/.test(file) &&
    !file.split('/').some((part, i, all) => part === '..' || part === '.' || (part === '' && i < all.length - 1))
  );
}

// NUL-separated names, as `git diff -z` and --changed give them, read as UTF-8.
export const splitNul = (bytes) => new TextDecoder('utf-8').decode(bytes).split('\0').filter((n) => n.length > 0);

// The paths `head` adds, changes or removes against `base`, as git names them: `git diff -z`, so each
// name is its bytes as they are, never quoted (a name with a quote or a letter outside ASCII would
// otherwise come quoted and escaped, and place nowhere).
export function changedFiles(base, head, cwd = root) {
  const r = spawnSync('git', ['diff', '-z', '--name-only', '--no-renames', base, head], { cwd, maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`FAILED: git diff ${base} ${head}: ${r.stderr}`);
  return splitNul(r.stdout);
}

// The plan for the changed paths, as { everything: [why], why: Map(crate folder => [why]), steps:
// { step: [crate name] } }. `context` holds the crates (cratesFromMetadata with `dev`), what they
// compile in (compiledIn), READS (readsOf), the workflow's paths (a matcher) and the steps (STEPS, or
// made-up ones in a test); `all`, a reason to run every step on all its crates whatever changed. See
// the header for the rules.
export function plan(changed, context, { all } = {}) {
  const { crates, compiled = { files: {}, folders: [] }, reads = [], inWorkflow = () => true, steps: stepsOf = STEPS } = context;
  const byDir = new Map(crates.map((c) => [c.dir, c]));
  const nameOf = (dir) => byDir.get(dir)?.name ?? dir;
  const holding = holdingOf(crates);
  const shared = picomatch(SHARED, { dot: true });
  const notRust = picomatch(NOT_RUST, { dot: true });
  const buildScripts = new Set(crates.map((c) => c.buildScript).filter(Boolean));
  const everything = all ? [all] : [];
  const why = new Map();
  const note = (dir, words) => {
    if (!why.has(dir)) why.set(dir, []);
    if (!why.get(dir).includes(words)) why.get(dir).push(words);
  };
  for (const file of changed) {
    if (!placeable(file)) {
      everything.push(`${JSON.stringify(file)} (a path the plan cannot place)`);
      continue;
    }
    const home = holding(file);
    if (shared(file)) {
      everything.push(`${file} (what every crate is built with)`);
      continue;
    }
    if (buildScripts.has(file)) {
      everything.push(`${file} (a build script)`);
      continue;
    }
    // The crates the file reaches first, each with why; the first reason given stands.
    const because = new Map();
    const claim = (dir, words) => because.has(dir) || because.set(dir, words);
    for (const dir of compiled.files[file] ?? []) claim(dir, `it compiles in or reads ${file}`);
    for (const f of compiled.folders) if (file.startsWith(f.at)) claim(f.dir, `it compiles in or reads ${file}`);
    for (const r of reads) if (r.at.endsWith('/') ? file.startsWith(r.at) : file === r.at) claim(r.dir, `it compiles in or reads ${file}`);
    const words = !file.endsWith('.rs') && (notRust(file) || (file.endsWith('.md') && !home));
    if (home && !words) claim(home.dir, `${file} changed`);
    if (CONFIG.test(file)) {
      const folder = file.slice(0, file.lastIndexOf('/') + 1);
      for (const c of crates) if (c.dir.startsWith(folder)) claim(c.dir, `it is under ${file}`);
    }
    if (!because.size) {
      if (!words && inWorkflow(file)) everything.push(`${file} (in the workflow's paths, and no crate claims it)`);
      continue;
    }
    const reached = dependents(new Set(because.keys()), crates);
    reached.forEach((dir, i) => {
      if (because.has(dir)) note(dir, because.get(dir));
      else {
        const via = byDir.get(dir).deps.find((d) => {
          const at = reached.indexOf(d);
          return at >= 0 && at < i;
        });
        note(dir, `it depends on ${nameOf(via)}`);
      }
    });
  }
  // The tests of a crate that build with a reached crate (a dev-dependency) run too.
  const reachedNow = new Set(why.keys());
  for (const c of crates) {
    if (reachedNow.has(c.dir)) continue;
    const used = (c.devDeps ?? []).filter((d) => reachedNow.has(d));
    if (used.length) note(c.dir, `its tests use ${used.map(nameOf).join(', ')}`);
  }
  // A step's crates that switch on a feature its build would leave off join it; round the steps again
  // while any crate joins, since a crate that joins a later step may be a crate of an earlier one too
  // (construct-transport is in the steps construct and transport), whose build then grows.
  if (!everything.length) {
    for (let grew = true; grew; ) {
      grew = false;
      for (const [step, matches] of Object.entries(stepsOf)) {
        const universe = crates.filter(matches);
        const chosen = universe.filter((c) => why.has(c.dir)).map((c) => c.dir);
        if (!chosen.length) continue;
        for (const [dir, words] of featureJoiners(chosen, universe, crates, { allFeatures: ALL_FEATURES.includes(step) })) {
          if (!why.has(dir)) grew = true;
          note(dir, words);
        }
      }
    }
  }
  const steps = {};
  for (const [step, matches] of Object.entries(stepsOf)) {
    steps[step] = crates
      .filter((c) => matches(c) && (everything.length > 0 || why.has(c.dir)))
      .map((c) => c.name)
      .sort();
  }
  return { everything, why, steps };
}

// The context plan needs, read from the repository and the crates' metadata (one workspace a line).
export function context(metadataLines, { list, readText } = {}) {
  const crates = cratesFromMetadata(metadataLines, { dev: true });
  const listIn =
    list ??
    ((dir) => {
      if (!fs.existsSync(path.join(root, dir))) return [];
      return fs.readdirSync(path.join(root, dir), { recursive: true }).map((f) => `${dir}${f.split(path.sep).join('/')}`);
    });
  const read = readText ?? ((f) => (fs.existsSync(path.join(root, f)) ? fs.readFileSync(path.join(root, f), 'utf8') : undefined));
  for (const [step, matches] of Object.entries(STEPS)) {
    if (!crates.some(matches)) throw new Error(`FAILED: the step ${step} names no crate of the metadata (renamed or moved?)`);
  }
  return {
    crates,
    compiled: compiledIn(crates, listIn, read),
    reads: readsOf(crates, read),
    inWorkflow: workflowPaths(read(WORKFLOW)),
  };
}

// The plan in words: why each crate was chosen, and what each step runs on.
export function describe(result, crates) {
  const nameOf = new Map(crates.map((c) => [c.dir, c.name]));
  const lines = [];
  if (result.everything.length) {
    lines.push(`Every step runs on all its crates: ${result.everything.slice(0, 5).join('; ')}${result.everything.length > 5 ? '; ...' : ''}`);
  } else {
    lines.push(`${result.why.size} crates reached:`);
    for (const [dir, words] of [...result.why].sort((a, b) => nameOf.get(a[0]).localeCompare(nameOf.get(b[0])))) {
      lines.push(`  ${nameOf.get(dir)}: ${words.slice(0, 3).join('; ')}${words.length > 3 ? '; ...' : ''}`);
    }
  }
  lines.push('Steps:');
  for (const [step, names] of Object.entries(result.steps)) lines.push(`  ${step}: ${names.length ? names.join(' ') : '(not run)'}`);
  return lines;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const arg = (name) => {
    const at = process.argv.indexOf(name);
    return at > 0 ? process.argv[at + 1] : undefined;
  };
  const metadataFile = arg('--metadata');
  const all = arg('--everything');
  let changed;
  if (all) changed = [];
  else if (arg('--base')) changed = changedFiles(arg('--base'), arg('--head') ?? 'HEAD');
  else if (arg('--changed')) changed = splitNul(fs.readFileSync(arg('--changed')));
  if (!metadataFile || !changed) {
    console.error('usage: node rust_targets.mjs (--base <commit> --head <commit> | --changed <file> | --everything <why>) --metadata <file> [--summary <file>]');
    process.exit(2);
  }
  const ctx = context(fs.readFileSync(metadataFile, 'utf8').split('\n'));
  const result = plan(changed, ctx, { all });
  const words = describe(result, ctx.crates);
  console.error(`${changed.length} paths changed`);
  for (const line of words) console.error(line);
  const summary = arg('--summary');
  if (summary) {
    fs.appendFileSync(summary, `## The Rust tests this change reaches\n\n${changed.length} paths changed.\n\n\`\`\`\n${words.join('\n')}\n\`\`\`\n`);
  }
  console.log(`everything=${result.everything.length > 0}`);
  for (const [step, names] of Object.entries(result.steps)) console.log(`${step}=${names.join(' ')}`);
}
