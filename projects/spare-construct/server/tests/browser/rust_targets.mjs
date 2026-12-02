// Which of the workflow's Rust steps a change runs, and on which crates: the job `rust-plan` of
// construct-server.yml (issue #1491). A pull request runs the clippy and tests of the crates its
// change reaches, never every crate's again for what main has already tested.
//
//   node rust_targets.mjs --changed <file> --metadata <file> [--summary <file>]
//     --changed   the paths the change touches, from the repository's root, one a line (on a pull
//                 request, its merge commit against the commit of the branch it lands on)
//     --metadata  cargo metadata of each workspace select.mjs's MANIFESTS names, one a line
//                 (`node select.mjs --write-metadata <file>` writes it)
//     --summary   a file to add the plan to, in Markdown (the job's summary)
// It prints, for $GITHUB_OUTPUT, `everything=true|false` and a line a step of STEPS,
// `<step>=<crate> <crate> ...`: the crates of that step the change reaches, sorted (none: the step
// does not run). On stderr it says why each crate was chosen.
//
// A change reaches a crate when it changes
//   - a file in the crate's folder (the deepest crate folder holding it): its code, tests, data or
//     manifest;
//   - a file the crate compiles in, from any of its sources, tests too: include_str!,
//     include_bytes!, include!, include_dir!, or a module's #[path] (compiledIn);
//   - a file the crate's code or tests read as they run from outside its folder, or a script the
//     workflow runs its tests with (READS); or
//   - a crate it depends on, at any depth (a dependency or a build-dependency, from cargo metadata:
//     select.mjs's dependents).
// A crate whose tests use a reached crate (a dev-dependency) has its tests run too; the crates that
// depend on it are not reached through it, since nothing they build links its tests.
//
// Every step runs on all its crates (`everything`) when the change touches what every crate is built
// with (SHARED: a workspace's manifest or lock, the toolchain, a cargo setting, this workflow, this
// plan's own code; and every build script, and a clippy setting in no crate's folder), or a file in
// the workflow's paths that nothing above claims: code no crate claims runs everything, never
// nothing. Markdown in no crate's folder, the notes, and the browser test's own files (NOT_RUST)
// reach no crate.
//
// Packages: picomatch (MIT) matches the globs, as in select.mjs (package.json pins it).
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
// crates. Globs from the repository's root. (Build scripts are found from cargo metadata, and a
// clippy setting counts here when it is in no crate's folder: see plan.)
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

// Files no Rust code builds with or reads: a change to one reaches no crate, unless a row of READS
// or a crate's sources (compiledIn) name it. Globs from the repository's root. Markdown in no crate's
// folder counts here too (see plan); Markdown in a crate's folder reaches the crate.
export const NOT_RUST = [
  `${CONSTRUCT}notes/**`,
  // The two-browser test and the Node tools beside it (a Rust source that names a file here is in a
  // crate a row of READS says reads it: a test of the plan checks it).
  `${BROWSER}**`,
];

// What Rust code reads from outside its own crate's folder as it builds or runs, and the scripts the
// workflow runs a crate's tests with: a change to a path here (a file, or a folder ending in '/')
// reaches the crate holding `by`, or the crate named `crate`. Every Rust source that names a path
// outside its folder (outsideNames) must be a row's `by`, or the plan's tests fail naming it.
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
  { by: `${CONSTRUCT}server/tests/swap.rs`, reads: [`${CONSTRUCT}app/`] },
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

// Rust sources outsideNames finds a `..` in that read nothing outside their crate, each with why.
export const NOT_READS = [
  { file: 'projects/kit/crates/kit-core/src/id.rs', why: 'its tests hold ".." among the ids it refuses; it reads no file' },
];

const holdingOf = (crates) => (file) =>
  crates.filter((c) => file.startsWith(c.dir)).sort((a, b) => b.dir.length - a.dir.length)[0];
const addTo = (map, key, value) => {
  if (!map[key]) map[key] = [];
  if (!map[key].includes(value)) map[key].push(value);
};

// What each crate compiles in, read from every .rs file in its folder, its tests' too: the files of
// include_str! and include_bytes! (select.mjs's includedFiles), a code file (include!), a folder
// (include_dir!, from the crate's folder) and a module's file (#[path], from the folder of the file
// naming it; a mod.rs brings the modules of its folder too). As { files: { file: [crate folder] },
// folders: [{ at: 'folder/', dir: crate folder }] }, from the repository's root.
export function compiledIn(crates, list, readText) {
  const files = includedFiles(crates, list, readText, { tests: true });
  const folders = [];
  const norm = (p) => path.posix.normalize(p);
  for (const c of crates) {
    for (const file of list(c.dir)) {
      if (!file.endsWith('.rs')) continue;
      const text = readText(file);
      const from = path.posix.dirname(file);
      for (const m of text.matchAll(/(?<![\w])include!\(\s*"([^"]+)"\s*\)/g)) addTo(files, norm(`${from}/${m[1]}`), c.dir);
      for (const m of text.matchAll(/include_dir!\(\s*"\$CARGO_MANIFEST_DIR\/([^"]+)"\s*\)/g)) {
        folders.push({ at: `${norm(`${c.dir}${m[1]}`).replace(/\/$/, '')}/`, dir: c.dir });
      }
      for (const m of text.matchAll(/#\[path\s*=\s*"([^"]+)"\s*\]/g)) {
        const target = norm(`${from}/${m[1]}`);
        addTo(files, target, c.dir);
        if (path.posix.basename(target) === 'mod.rs') folders.push({ at: `${path.posix.dirname(target)}/`, dir: c.dir });
      }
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

// The places in a Rust source that name a path outside its own folder, besides what compiledIn
// follows: a `..` step in a string ("../x", "x/../y", "..") that is not the path of include_str!,
// include_bytes!, include!, include_dir! or #[path], on a line that is not a comment; and a step up
// from CARGO_MANIFEST_DIR by parent() or ancestors(). The plan's tests require each source with one
// to be a READS row's `by`.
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
  return [...found];
}

// The plan for the changed paths, as { everything: [why], why: Map(crate folder => [why]), steps:
// { step: [crate name] } }. `context` holds the crates (cratesFromMetadata with `dev`), what they
// compile in (compiledIn), READS (readsOf) and the workflow's paths (a matcher): see the header for
// the rules.
export function plan(changed, context) {
  const { crates, compiled = { files: {}, folders: [] }, reads = [], inWorkflow = () => true } = context;
  const byDir = new Map(crates.map((c) => [c.dir, c]));
  const nameOf = (dir) => byDir.get(dir)?.name ?? dir;
  const holding = holdingOf(crates);
  const shared = picomatch(SHARED, { dot: true });
  const notRust = picomatch(NOT_RUST, { dot: true });
  const buildScripts = new Set(crates.map((c) => c.buildScript).filter(Boolean));
  const everything = [];
  const why = new Map();
  const note = (dir, words) => {
    if (!why.has(dir)) why.set(dir, []);
    if (!why.get(dir).includes(words)) why.get(dir).push(words);
  };
  for (const file of changed) {
    const home = holding(file);
    if (shared(file)) {
      everything.push(`${file} (what every crate is built with)`);
      continue;
    }
    if (buildScripts.has(file)) {
      everything.push(`${file} (a build script)`);
      continue;
    }
    if (/(^|\/)\.?clippy\.toml$/.test(file) && !home) {
      everything.push(`${file} (the lints of every crate under it)`);
      continue;
    }
    const start = new Set(compiled.files[file] ?? []);
    for (const f of compiled.folders) if (file.startsWith(f.at)) start.add(f.dir);
    for (const r of reads) if (r.at.endsWith('/') ? file.startsWith(r.at) : file === r.at) start.add(r.dir);
    const claimedBy = new Set(start);
    const words = notRust(file) || (file.endsWith('.md') && !home);
    if (home && !words) start.add(home.dir);
    if (!start.size) {
      if (!words && inWorkflow(file)) everything.push(`${file} (in the workflow's paths, and no crate claims it)`);
      continue;
    }
    const reached = dependents(start, crates);
    reached.forEach((dir, i) => {
      if (dir === home?.dir && start.has(dir) && !claimedBy.has(dir)) note(dir, `${file} changed`);
      else if (start.has(dir)) note(dir, `it compiles in or reads ${file}`);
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
  const steps = {};
  for (const [step, matches] of Object.entries(STEPS)) {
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
  const listIn = list ?? ((dir) => fs.readdirSync(path.join(root, dir), { recursive: true }).map((f) => `${dir}${f.split(path.sep).join('/')}`));
  const read = readText ?? ((f) => fs.readFileSync(path.join(root, f), 'utf8'));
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
  const changedFile = arg('--changed');
  const metadataFile = arg('--metadata');
  if (!changedFile || !metadataFile) {
    console.error('usage: node rust_targets.mjs --changed <file> --metadata <file> [--summary <file>]');
    process.exit(2);
  }
  const ctx = context(fs.readFileSync(metadataFile, 'utf8').split('\n'));
  const changed = fs.readFileSync(changedFile, 'utf8').split('\n').map((l) => l.trim()).filter(Boolean);
  const result = plan(changed, ctx);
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
