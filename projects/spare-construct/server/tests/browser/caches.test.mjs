// The build caches of every workflow (issues #1501 and #1529); the job rust-plan of construct-server.yml
// runs these tests. GitHub keeps 10 GB of caches for the whole repository and evicts the least recently
// used beyond that, so a cache step is saved by a push to main alone (a pull request restores main's), and
// each engine's browser sections (the job `sections` of construct-server.yml) restore the cache their
// checklist job saves, which builds the same release server on the same ARM machine, and save none of
// their own.
//
// rust-cache restores a cache only when its name, its paths and the runner are the saver's. Its name
// is `prefix-key`, then `shared-key` (or else `key` and the job's name), then the runner's system and
// architecture, then, only when `add-rust-environment-hash-key` is true, a hash of the environment
// (the version of every installed compiler, the variables whose names start CARGO, CC, CFLAGS, CXX,
// CMAKE or RUST, and any `env-vars` adds) and a hash of the lock files, the manifests and the
// toolchain files; its paths are `workspaces` and the other inputs. identity() below rebuilds the name
// and the paths from the workflow as rust-cache v2.9.3 does (its src/config.ts).
//
// A cache named without the environment hash (so that runners with different compilers installed
// meet under one name: the geometry engine's decision 32.90, held by geom-test's tests/queue_wiring.rs
// for the caches several jobs share) has no lock-file hash in its name either: left alone, the name
// never changes, the job that saves it restores it whole and writes nothing again. So the name carries
// the pinned toolchain and the hash of the lock files, manifests and toolchain files itself (`hashFiles`
// in its key, the same text in every job that shares the cache). The test of the rename is the proof,
// for every such cache of every workflow: a change to any of those files renames it, one to a source
// file renames none. The test of the prune holds that main's old copy of a renamed cache is deleted, and
// the one used last kept (cache-prune.yml). The test of the settings holds the settings each build sees
// equal, as the environment hash would have.
//
// Packages (pinned in package.json, with the ones they need in package-lock.json): @actions/expressions
// 0.3.62 (MIT, GitHub's own reader of its expression language) reads each name and condition, and
// @actions/glob 0.7.0 (MIT, the `hashFiles` GitHub's runner runs, with minimatch 10, BlueOak-1.0.0, a
// permissive licence like ISC) hashes the files a name asks for. Nothing here reads an expression or
// hashes a file of its own.
//
//   node --test caches.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Evaluator, Lexer, Parser, data } from '@actions/expressions';
import { create as globber, hashFiles as hashGlob } from '@actions/glob';
import YAML from 'yaml';
import { writeMetadata } from './select.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');
const server = path.resolve(here, '../..');
const workflows = path.join(root, '.github/workflows');
const parsedFiles = new Map();
const parsed = (file) => {
  if (!parsedFiles.has(file)) parsedFiles.set(file, YAML.parse(fs.readFileSync(path.join(workflows, file), 'utf8')));
  return parsedFiles.get(file);
};
const workflow = parsed('construct-server.yml');
const workflowFiles = fs.readdirSync(workflows).filter((f) => f.endsWith('.yml')).sort();

const RUST_CACHE = 'Swatinem/rust-cache@';
const TOOLCHAIN = 'dtolnay/rust-toolchain@';
const MAIN_PUSH = "${{ github.event_name == 'push' && github.ref == 'refs/heads/main' }}";
// Each engine the browser sections run on (scripts/browser-sections-plan.sh), and the checklist job
// that runs the server on it.
const CHECKLIST = { default: 'checklist', kernel: 'checklist-kernel' };
// What the toolchain step writes to the job's environment when the job has not set it (a run's log
// shows both in every later step's environment).
const TOOLCHAIN_SETS = { CARGO_INCREMENTAL: '0', CARGO_TERM_COLOR: 'always' };
// The environment variables rust-cache hashes (before `env-vars` adds to them).
const ENV_PREFIXES = ['CARGO', 'CC', 'CFLAGS', 'CXX', 'CMAKE', 'RUST'];
// The inputs folded into identity()'s name and paths, or that say only whether a run saves.
const FOLDED = ['save-if', 'prefix-key', 'shared-key', 'key', 'add-job-id-key', 'add-rust-environment-hash-key', 'workspaces'];

// Every rust-cache step of every workflow: { file, doc, name (the job's), job, step }.
const allCaches = workflowFiles.flatMap((file) => {
  const doc = parsed(file);
  return Object.entries(doc.jobs ?? {}).flatMap(([name, job]) =>
    (job.steps ?? []).filter((step) => step.uses?.startsWith(RUST_CACHE)).map((step) => ({ file, doc, name, job, step })));
});
const caches = allCaches.filter((c) => c.file === 'construct-server.yml');

// The text of a cache's name as rust-cache builds it, up to the runner's system (which one runner
// fixes), with any expression of the workflow still in it.
function nameText({ name, step }) {
  const given = step.with ?? {};
  let text = String(given['prefix-key'] ?? 'v0-rust');
  if (given['shared-key']) {
    text += `-${given['shared-key']}`;
  } else {
    if (given.key) text += `-${given.key}`;
    if (String(given['add-job-id-key'] ?? 'true') === 'true') text += `-${name}`;
  }
  return text;
}

// The folders of a cache's workspaces, from the repository's root.
const workspaceDirs = (step) => String(step.with?.workspaces ?? '.').trim().split('\n').map((line) => path.posix.normalize(line.split('->')[0].trim()));

function identity(cache) {
  const { name, doc, job, step } = cache;
  const given = step.with ?? {};
  const input = (key, otherwise) => String(given[key] ?? otherwise);
  const workspaces = input('workspaces', '.').trim().split('\n').map((line) => {
    const [dir, target = 'target'] = line.split('->').map((s) => s.trim());
    return path.posix.join(dir, target);
  });
  const toolchains = job.steps.slice(0, job.steps.indexOf(step)).filter((s) => s.uses?.startsWith(TOOLCHAIN));
  assert.equal(toolchains.length, 1, `the job ${name} sets up its compiler once, before its cache`);
  const prefixes = [...ENV_PREFIXES, ...input('env-vars', '').split(/\s+/).filter(Boolean)];
  // Without the hash the environment is not in the name at all.
  const hashed = input('add-rust-environment-hash-key', 'true') === 'true';
  const env = !hashed ? null : Object.entries({ ...TOOLCHAIN_SETS, ...doc.env, ...job.env, ...step.env })
    .filter(([key, value]) => prefixes.some((p) => key.startsWith(p)) && String(value) !== '')
    .map(([key, value]) => `${key}=${value}`)
    .sort();
  const inputs = Object.fromEntries(Object.entries(given).filter(([key]) => !FOLDED.includes(key)));
  return { name: nameText(cache), workspaces, inputs, runner: job['runs-on'], compiler: toolchains[0].with?.toolchain, env };
}

// The expressions of GitHub Actions, read by @actions/expressions. A template is plain text with
// `${{ expression }}` in it; the expression is read, and `hashFiles` (which the package leaves to its
// user, since it reads files) is answered by @actions/glob.
const CONTEXTS = ['github', 'env', 'vars', 'job', 'jobs', 'steps', 'runner', 'secrets', 'strategy', 'matrix', 'needs', 'inputs'];
const HASH_FILES = { name: 'hashFiles', minArgs: 1, maxArgs: 255 };

// A template cut into its plain text and its expressions. An expression ends at the first `}}` that is
// not inside a quoted string, so `format('{0}', x)` is read whole.
function pieces(template) {
  const text = String(template);
  const out = [];
  for (let at = 0; at < text.length;) {
    const open = text.indexOf('${{', at);
    if (open < 0) {
      out.push({ text: text.slice(at) });
      break;
    }
    if (open > at) out.push({ text: text.slice(at, open) });
    let quoted = false;
    let close = open + 3;
    for (; close < text.length; close++) {
      if (text[close] === "'") quoted = !quoted;
      else if (!quoted && text.startsWith('}}', close)) break;
    }
    assert.ok(close < text.length, `the expression in ${text} is closed`);
    out.push({ expression: text.slice(open + 3, close).trim() });
    at = close + 2;
  }
  return out;
}

// What the contexts hold, for a name or a condition: only what the caller gives, so anything else is
// empty, as it is in a run before its steps have run.
function contexts(given) {
  const dictionary = new data.Dictionary();
  for (const name of CONTEXTS) dictionary.add(name, JSON.parse(JSON.stringify(given[name] ?? {}), data.reviver));
  return dictionary;
}

function read(expression) {
  const lexed = new Lexer(expression).lex();
  assert.equal(lexed.err, undefined, `${expression} is lexed`);
  return new Parser(lexed.tokens, CONTEXTS, [HASH_FILES]).parse();
}

// The template as GitHub renders it, with `hashFiles` answered by `digest(patterns)`.
function render(template, given, digest = () => assert.fail('this template names no hashFiles')) {
  const functions = new Map([['hashfiles', { ...HASH_FILES, call: (...args) => new data.StringData(digest(args.map((a) => a.coerceString()))) }]]);
  const dictionary = contexts(given);
  return pieces(template).map((p) => {
    if (p.text !== undefined) return p.text;
    for (const m of p.expression.matchAll(/\benv\.(\w+)/g)) assert.ok(m[1] in (given.env ?? {}), `env.${m[1]} is set where the name is made`);
    return new Evaluator(read(p.expression), dictionary, functions).evaluate().coerceString();
  }).join('');
}

// The checkout a job hashes in: the tracked files that a name can ask for (lock files, manifests,
// toolchain and cargo settings files) and one file of each other kind, all empty, in a folder of their
// own (a fresh checkout holds the tracked files; what they hold does not change which files a glob
// takes, and a change to one is a byte added). A name that hashes files that are not these is caught
// by the other kinds.
let trackedFiles;
let trackedSet;
function tracked() {
  if (!trackedFiles) {
    const r = spawnSync('git', ['ls-files', '-z'], { cwd: root, maxBuffer: 1 << 28 });
    assert.equal(r.status, 0, `git ls-files: ${r.stderr}`);
    trackedFiles = new TextDecoder('utf-8').decode(r.stdout).split('\0').filter(Boolean).sort();
    trackedSet = new Set(trackedFiles);
  }
  return trackedFiles;
}
const isTracked = (file) => (tracked(), trackedSet.has(file));
const isInput = (f) => /(^|\/)(Cargo\.(toml|lock)|rust-toolchain(\.toml)?)$/.test(f) || /(^|\/)\.cargo\/config(\.toml)?$/.test(f);
// One tracked file of each kind that no build's name asks for.
const probes = () => ['.rs', '.md', '.mjs', '.json', '.yml', '.toml'].map((ext) => tracked().find((f) => f.endsWith(ext) && !isInput(f)));
// The checkout as it is ('plain'), and one with every file there that a workspace's build may come to
// read and the checkout lacks ('every': a toolchain or cargo settings file in a folder that has none).
const checkouts = {};
function checkoutDir(kind = 'plain') {
  if (!checkouts[kind]) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'caches-checkout-'));
    const lacking = kind === 'every' ? [...new Set(renamed().flatMap((c) => workspaceDirs(c.step).flatMap(builtFrom)))].filter((f) => !isTracked(f)) : [];
    for (const file of [...tracked().filter(isInput), ...probes(), ...lacking]) {
      fs.mkdirSync(path.join(dir, path.dirname(file)), { recursive: true });
      fs.writeFileSync(path.join(dir, file), '');
    }
    checkouts[kind] = dir;
  }
  return checkouts[kind];
}
after(() => Object.values(checkouts).forEach((dir) => fs.rmSync(dir, { recursive: true, force: true })));

// @actions/glob's debug lines go to the output; they say nothing here.
async function quietly(run) {
  const write = process.stdout.write;
  process.stdout.write = function (chunk, ...rest) {
    return String(chunk).startsWith('::debug::') ? true : write.call(this, chunk, ...rest);
  };
  try {
    return await run();
  } finally {
    process.stdout.write = write;
  }
}
// In the checkout, as a job runs (its globs are from the working folder), with `edited` files one byte
// longer and `added` files there that the checkout lacks.
const digests = new Map();
async function inCheckout(edited, added, run, kind = 'plain') {
  const dir = checkoutDir(kind);
  const cwd = process.cwd();
  const touched = [...edited, ...added];
  for (const file of added) {
    fs.mkdirSync(path.join(dir, path.dirname(file)), { recursive: true });
    fs.writeFileSync(path.join(dir, file), '');
  }
  for (const file of edited) fs.appendFileSync(path.join(dir, file), '\n');
  process.chdir(dir);
  try {
    return await quietly(run);
  } finally {
    process.chdir(cwd);
    for (const file of touched) {
      if (added.includes(file)) fs.rmSync(path.join(dir, file), { force: true });
      else fs.writeFileSync(path.join(dir, file), '');
    }
  }
}
async function digestOf(patterns, edited, added) {
  const key = JSON.stringify([patterns, [...edited].sort(), [...added].sort()]);
  if (!digests.has(key)) digests.set(key, await inCheckout(edited, added, () => hashGlob(patterns.join('\n'), checkoutDir())));
  return digests.get(key);
}
// The files a glob takes in the checkout that holds every file a build may come to read.
const globbed = new Map();
async function matched(glob) {
  if (!globbed.has(glob)) {
    const dir = checkoutDir('every');
    globbed.set(glob, await inCheckout([], [], async () => (await (await globber(glob)).glob()).map((f) => path.relative(dir, f).replaceAll('\\', '/')), 'every'));
  }
  return globbed.get(glob);
}

// What GitHub gives a cache's name: the template rendered with the workflow's `env` (and the matrix's
// and the steps' values, empty unless given), and `hashFiles` answered over the checkout, whose
// `edited` files are changed and `added` files new.
async function evaluate(template, { env = {}, matrix = {}, edited = [], added = [], globs = [] } = {}) {
  const wanted = new Map();
  const given = { env, matrix };
  render(template, given, (patterns) => {
    wanted.set(patterns.join('\0'), patterns);
    return '';
  });
  const answers = new Map();
  for (const [key, patterns] of wanted) {
    globs.push(...patterns);
    answers.set(key, await digestOf(patterns, edited, added));
  }
  return render(template, given, (patterns) => answers.get(patterns.join('\0')));
}

// The crates of each Rust workspace, from `cargo metadata --no-deps` as the plan job runs it (the
// workspaces of select.mjs's MANIFESTS): the manifests of each workspace's members by the workspace's
// folder from the repository's root, which is what rust-cache reads (its getWorkspaceMembers).
let members;
function membersOf(dir) {
  if (!members) {
    let file = process.env.RUST_TARGETS_METADATA;
    if (!file) {
      file = path.join(os.tmpdir(), `caches-metadata-${process.pid}.jsonl`);
      writeMetadata(file);
    }
    const metas = fs.readFileSync(file, 'utf8').split('\n').filter((l) => l.trim()).map((l) => JSON.parse(l));
    // The repository's root workspace is the first line.
    const slashed = (p) => p.replaceAll('\\', '/').replace(/\/?$/, '/');
    const base = slashed(metas[0].workspace_root);
    const rel = (p) => {
      assert.ok(slashed(p).startsWith(base), `${p} is inside ${base}`);
      return slashed(p).slice(base.length).replace(/\/$/, '') || '.';
    };
    members = new Map(metas.map((meta) => [rel(meta.workspace_root), meta.packages.map((p) => rel(p.manifest_path))]));
  }
  assert.ok(members.has(dir), `cargo metadata holds the workspace ${dir} (MANIFESTS of select.mjs)`);
  return members.get(dir);
}

// What a workspace is built from, that rust-cache reads for its hash: the workspace's lock file and
// manifest and each member's manifest, which are all tracked, and the toolchain and cargo settings
// files of its folder and every folder above it (rustup and cargo look upward), which may be there
// or not yet: a file added later renames the cache as one changed does.
function builtFrom(dir) {
  const files = new Set([path.posix.join(dir, 'Cargo.lock'), path.posix.join(dir, 'Cargo.toml'), ...membersOf(dir)]);
  for (const file of files) assert.ok(isTracked(file), `${file} is tracked`);
  for (let d = dir; ; d = path.posix.dirname(d)) {
    for (const file of ['rust-toolchain.toml', '.cargo/config.toml']) files.add(path.posix.join(d, file));
    if (d === '.') break;
  }
  return [...files].sort();
}

// The values a job's matrix takes: its axes crossed, and each `include` alone (a matrix that a
// `fromJSON` gives is not known here: one run with nothing in it).
function matrixCombos(job) {
  const matrix = job.strategy?.matrix;
  if (!matrix || typeof matrix !== 'object') return [{}];
  const { include = [], exclude: _exclude, ...axes } = matrix;
  let combos = [{}];
  for (const [axis, values] of Object.entries(axes)) {
    if (Array.isArray(values)) combos = combos.flatMap((c) => values.map((v) => ({ ...c, [axis]: v })));
  }
  if (Array.isArray(include)) combos.push(...include);
  assert.ok(combos.length <= 2000, 'a matrix this test can cross');
  return combos;
}

test('every build cache of this workflow is saved by a push to main alone; the browser sections save none', () => {
  assert.ok(caches.some((c) => c.name !== 'sections'), 'the workflow has caches');
  for (const { name, step } of caches) {
    const saveIf = step.with?.['save-if'];
    if (name === 'sections') assert.equal(saveIf, false, 'the browser sections save no cache');
    else assert.equal(saveIf, MAIN_PUSH, `the job ${name}'s cache is saved by a push to main alone`);
  }
});

test('no workflow saves a build cache for a pull request, and each one that saves runs on a push to main', () => {
  const pull = { event_name: 'pull_request', ref: 'refs/pull/7/merge', ref_name: '7/merge', base_ref: 'main', head_ref: 'branch' };
  const queue = { event_name: 'merge_group', ref: 'refs/heads/gh-readonly-queue/main/pr-7-0123abc', ref_name: 'gh-readonly-queue/main/pr-7-0123abc' };
  assert.ok(allCaches.length > 40, 'the workflows have their caches');
  for (const { file, doc, name, job, step } of allCaches) {
    const label = `the ${file}'s job ${name}`;
    const saveIf = step.with?.['save-if'];
    // rust-cache saves when the input reads `true`, and by default (no input) always.
    assert.notEqual(saveIf, undefined, `${label}: its cache has a save-if`);
    for (const github of [pull, queue]) {
      for (const matrix of matrixCombos(job)) {
        const saves = render(String(saveIf), { github, matrix, env: doc.env }).toLowerCase() === 'true';
        assert.equal(saves, false, `${label}: its cache is not saved for a ${github.event_name} (matrix ${JSON.stringify(matrix)})`);
      }
    }
    // What saves is a push to main: so the workflow has to run on one.
    if (saveIf !== false) {
      const push = (doc.on ?? doc[true])?.push;
      assert.ok(push && (!push.branches || push.branches.includes('main')), `${label}: ${file} runs on a push to main, which is what saves its cache`);
    }
  }
});

test("each engine's browser sections restore the cache its checklist job saves, and that one alone", () => {
  const plan = fs.readFileSync(path.join(server, 'scripts/browser-sections-plan.sh'), 'utf8');
  assert.deepEqual(plan.match(/^for engine in (.+); do$/m)?.[1].split(' '), Object.keys(CHECKLIST));
  const sections = caches.filter((c) => c.name === 'sections');
  for (const [engine, from] of Object.entries(CHECKLIST)) {
    // The checklist job runs the server on that engine (STACK_GEOMETRY, as the sections' run does).
    assert.equal(workflow.jobs[from].env?.STACK_GEOMETRY, engine === 'default' ? undefined : engine);
    const theirs = caches.filter((c) => c.name === from);
    assert.equal(theirs.length, 1, `the job ${from} has one cache`);
    const mine = sections.filter((c) => c.step.if === undefined || c.step.if === `matrix.engine == '${engine}'`);
    assert.equal(mine.length, 1, `the ${engine} engine's sections restore one cache`);
    // The name includes the hash of the lock files (its text, the same in both), so the job that saves
    // it and the jobs that restore it compute it one way.
    assert.deepEqual(identity(mine[0]), identity(theirs[0]), `the ${engine} engine's sections restore the job ${from}'s cache`);
  }
});

// Every cache of every workflow that leaves the environment hash out of its name (the shared ones of
// decision 32.90 and the rest: issues #1501 and #1529).
function renamed() {
  return allCaches.filter(({ step }) => String(step.with?.['add-rust-environment-hash-key'] ?? 'true') === 'false');
}

test('the names are read by the packages: a choice, a format with braces in its text, and a hash of several globs', async () => {
  const env = { RUST_TOOLCHAIN: '1.99.0' };
  assert.equal(render("k-${{ matrix.mode == 'release' && (matrix.k <= 11 && 'checked' || 'shipped') || 'debug' }}", { matrix: { mode: 'release', k: 12 } }), 'k-shipped');
  assert.equal(render("${{ format('native-{0}-{1}', matrix.k <= 40 && 'goldens' || 'num', steps.cpu.outputs.digest) }}-x", { matrix: { k: 41 } }), 'native-num--x');
  assert.equal(render('${{ env.RUST_TOOLCHAIN }}', { env }), '1.99.0');
  // A name that holds a hash of files holds the hash GitHub's own hashFiles gives.
  const one = await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}");
  assert.match(one, /^[0-9a-f]{64}$/);
  assert.equal(await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}"), one);
  assert.notEqual(await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}", { edited: ['Cargo.lock'] }), one);
  assert.equal(await evaluate("${{ hashFiles('no/such/Cargo.lock') }}"), '');
  assert.throws(() => render('${{ env.NOT_SET }}', { env }), /env\.NOT_SET is set/);
});

// The lock file of a cache's first workspace.
const lockOf = (cache) => path.posix.join(workspaceDirs(cache.step)[0], 'Cargo.lock');

test('a change to a lock file, a manifest or a toolchain file renames every cache that leaves out the environment hash, and a change to a source file does not', async () => {
  const all = renamed();
  assert.ok(all.length >= 33, `the workflows have their ${all.length} caches that leave out the environment hash`);
  // The caches this issue names are in the list: a cache of each of the four workflows of issue #1529.
  for (const [file, job] of [['kernel.yml', 'guard'], ['kernel.yml', 'lint'], ['kernel-gate.yml', 'clippy'], ['kernel-dev.yml', 'wasm'], ['kernel-golden.yml', 'fixtures']]) {
    assert.ok(all.some((c) => c.file === file && c.name === job), `the ${file}'s job ${job} is checked here`);
  }
  const others = probes();
  for (const cache of all) {
    const label = `the ${cache.file}'s job ${cache.name}`;
    const env = { ...cache.doc.env, ...cache.job.env, ...cache.step.env };
    const globs = [];
    const named = (extra = {}) => evaluate(nameText(cache), { env: { ...env, ...extra.env }, edited: extra.edited ?? [], added: extra.added ?? [], globs });
    const base = await named();
    assert.ok(globs.length > 0, `${label} hashes files in its name`);
    // The files its globs take (hashFiles hashes each file a glob takes, so a file a glob takes is a
    // file whose change renames the name). Every glob takes some file the checkout has, so none is a
    // typing slip that drops out of the hash.
    const taken = new Set();
    for (const glob of new Set(globs)) {
      const files = await matched(glob);
      assert.ok(files.some(isTracked), `${label}: the glob ${glob} matches a tracked file`);
      files.forEach((f) => taken.add(f));
    }
    // Each file the cache's workspaces are built from is taken: a lock file, a manifest, each member's
    // manifest, and the toolchain and cargo settings files of every folder from the workspace up, which
    // may not be there yet (a file added later renames the cache as one changed does).
    const built = [...new Set(workspaceDirs(cache.step).flatMap(builtFrom))];
    assert.ok(built.length >= 3, `${label}: has files to hash`);
    for (const file of built) assert.ok(taken.has(file), `${label}: its globs take ${file}, so a change to it renames the cache`);
    // And nothing else: a source file, a note, a script, a setting no build hashes changes no name, or no
    // cache would be reused.
    for (const other of others) assert.ok(!taken.has(other), `${label}: its globs leave ${other}, so a change to it leaves the name`);
    // The name itself, hashed by the package: the pinned compiler, a file changed, a file added, and the
    // files that are not taken, changed.
    assert.notEqual(await named({ env: { RUST_TOOLCHAIN: '0.0.0' } }), base, `${label}: a change of the toolchain renames it`);
    assert.notEqual(await named({ edited: [lockOf(cache)] }), base, `${label}: a change to ${lockOf(cache)} renames it`);
    const lacking = built.find((f) => !isTracked(f));
    if (lacking) assert.notEqual(await named({ added: [lacking] }), base, `${label}: a new ${lacking} renames it`);
    assert.equal(await named({ edited: others }), base, `${label}: a change to a source file, a note, a script or a setting leaves its name`);
  }
});

test('decision 32.90 records what the workflows do: no workflow that renames caches is called unchanged, and the old names it leaves behind are named', () => {
  const decisions = fs.readFileSync(path.join(root, 'projects/engines/geometry/architecture/32-decisions.md'), 'utf8');
  const start = decisions.indexOf('\n## 32.90 ');
  assert.ok(start >= 0, 'the decisions hold 32.90');
  const record = decisions.slice(start + 1, decisions.indexOf('\n## ', start + 1));
  const all = renamed();
  // A workflow whose caches carry the lock hash in their names is not one the record says is unchanged.
  for (const file of new Set(all.map((c) => c.file))) {
    assert.doesNotMatch(record, new RegExp(`\`${file.replace('.', '\\.')}\`[^.\\n]*\\bunchanged`), `32.90 does not call ${file} unchanged`);
  }
  // The caches of the Construct server that this decision renamed are named under "Old names": the prune
  // leaves the copy under each old name, which no run restores, to GitHub's seven days or to main.
  const old = record.slice(record.indexOf('**Old names.**'), record.indexOf('**Proof'));
  assert.ok(old.length > 100, '32.90 has its old names');
  for (const cache of all.filter((c) => c.file === 'construct-server.yml')) {
    const key = String(cache.step.with['shared-key'] ?? cache.step.with.key);
    const word = key.replace(/-(default|[0-9a-f]{40}|\$\{\{).*$/, '');
    assert.ok(old.includes(word), `32.90's old names include ${word}, the cache of the job ${cache.name}`);
  }
  // The prune's own words: what it keeps is what a run restored last, and a key's hashes are 8 digits.
  assert.match(old, /last_accessed_at/, '32.90 says the prune keeps the copy used last');
  assert.doesNotMatch(record, /40-digit/, '32.90 has no 40-digit hash');
});

test('the job rust-plan runs these tests on every run of the workflow, and a change to a workflow they read runs it', () => {
  const plan = workflow.jobs['rust-plan'];
  assert.equal(plan.if, undefined);
  assert.ok(plan.steps.some((s) => /^node --test (\S+ )*caches\.test\.mjs( |$)/m.test(s.run ?? '')), 'a step of rust-plan runs caches.test.mjs');
  // The workflows this file reads: each has to be in the paths that start this one, or a change to
  // it alone skips the tests of it (cache-prune.yml is read by the test of the prune).
  const read = ['cache-prune.yml', ...new Set(allCaches.map((c) => c.file))].sort();
  for (const event of ['pull_request', 'push']) {
    const paths = workflow.on[event].paths;
    for (const file of read) assert.ok(paths.includes(`.github/workflows/${file}`), `a change to ${file} runs this workflow on a ${event}`);
  }
});

test("the sections build the server as the checklist does, so the cache they share holds that build", () => {
  const build = (text) => text.match(/^ *(cargo build .*)$/m)?.[1].replace(' --locked', '');
  const checklist = build(fs.readFileSync(path.join(server, 'scripts/run-checklist.sh'), 'utf8'));
  assert.match(checklist, / --release .*"\$\{features\[@\]\}"$/);
  const sections = workflow.jobs.sections.steps.find((s) => s.name === 'Build the server');
  assert.equal(build(sections.run), checklist);
  // Each checklist job runs that build, and the kernel's runs build the kernel's package too.
  const runs = (job) => job.steps.map((s) => s.run ?? '').join('\n');
  const stepRunning = (job, script) => job.steps.find((s) => new RegExp(`^bash scripts/${script}\\.sh$`, 'm').test(s.run ?? ''));
  for (const [engine, from] of Object.entries(CHECKLIST)) {
    assert.match(runs(workflow.jobs[from]), /^bash scripts\/run-checklist\.sh$/m, `the job ${from} builds the server`);
    assert.equal(stepRunning(workflow.jobs[from], 'build-shapes-kernel') !== undefined, engine === 'kernel', `the job ${from} builds the kernel's package`);
  }
  // The shared caches are named without the environment hash, so the settings each build sees are held
  // equal here, as the hash would have: every variable rust-cache hashes (names starting CARGO, CC,
  // CFLAGS, CXX, CMAKE or RUST, so RUSTFLAGS and RUST_MIN_STACK too, as well as the CARGO ones), with
  // an empty one as none. A setting only one of the two jobs had would restore a build the other
  // cannot use. The sections' steps are read for each engine, as the matrix runs them.
  const settings = (job, step, matrix) => Object.entries({ ...TOOLCHAIN_SETS, ...workflow.env, ...job.env, ...step.env })
    .filter(([key]) => ENV_PREFIXES.some((p) => key.startsWith(p)))
    .map(([key, value]) => [key, render(value, { env: workflow.env, matrix })])
    .filter(([, value]) => value !== '')
    .map(([key, value]) => `${key}=${value}`)
    .sort();
  const packageBuild = workflow.jobs.sections.steps.find((s) => s.name === "Build the kernel's package for the browser");
  assert.equal(packageBuild.if, "matrix.engine == 'kernel'");
  for (const [engine, from] of Object.entries(CHECKLIST)) {
    const matrix = { engine };
    const job = workflow.jobs[from];
    const theirs = settings(job, stepRunning(job, 'run-checklist'), matrix);
    assert.deepEqual(theirs, settings(workflow.jobs.sections, sections, matrix), `the job ${from} builds the server with the sections' settings`);
    if (engine === 'kernel') {
      assert.deepEqual(settings(job, stepRunning(job, 'build-shapes-kernel'), matrix), settings(workflow.jobs.sections, packageBuild, matrix), `the job ${from} builds the kernel's package with the sections' settings`);
    }
  }
});

// cache-prune.yml's script, run as the workflow runs it, on a table of caches and the numbers of the
// pull requests that are open: a `gh` that answers from the table (its fields in the order the script's
// own jq asks for them) and writes down each cache the script deletes. Returns the ids deleted.
function prune(t, rows, open = []) {
  const script = Object.values(parsed('cache-prune.yml').jobs).flatMap((job) => job.steps).map((s) => s.run ?? '').join('\n');
  assert.match(script, /gh api -X DELETE/, 'cache-prune.yml deletes with gh api');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'caches-prune-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const fields = ['id', 'ref', 'key', 'created_at', 'last_accessed_at', 'size_in_bytes'];
  fs.writeFileSync(path.join(dir, 'caches.tsv'), [fields, ...rows.map((r) => fields.map((f) => r[f] ?? ''))].map((r) => r.join('\t')).join('\n') + '\n');
  fs.writeFileSync(path.join(dir, 'open'), open.map((n) => `${n}\n`).join(''));
  fs.writeFileSync(path.join(dir, 'deleted'), '');
  fs.mkdirSync(path.join(dir, 'bin'));
  fs.writeFileSync(path.join(dir, 'bin/gh'), [
    '#!/usr/bin/env bash',
    'set -euo pipefail',
    'case "$1" in',
    '  pr) cat "$STUB/open" ;;',
    '  api)',
    '    shift',
    '    if [ "$1" = "-X" ]; then echo "${3##*/}" >> "$STUB/deleted"; exit 0; fi',
    "    jq=''",
    '    while [ $# -gt 0 ]; do if [ "$1" = "--jq" ]; then jq=$2; fi; shift; done',
    // The columns the script's jq lists, in its order.
    `    fields=$(printf '%s' "$jq" | sed -E 's/.*\\|[[:space:]]*\\[([^]]*)\\][[:space:]]*\\|.*/\\1/' | tr -d ' .')`,
    `    awk -F'\\t' -v fields="$fields" 'BEGIN { n = split(fields, f, ",") } NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next } { out = ""; for (j = 1; j <= n; j++) { if (!(f[j] in col)) { print "no column " f[j] > "/dev/stderr"; exit 3 } out = out (j > 1 ? "\\t" : "") $(col[f[j]]) } print out }' "$STUB/caches.tsv"`,
    '    ;;',
    'esac',
    '',
  ].join('\n'), { mode: 0o755 });
  fs.writeFileSync(path.join(dir, 'prune.sh'), script);
  const slashed = dir.replaceAll('\\', '/');
  const r = spawnSync('bash', [`${slashed}/prune.sh`], {
    encoding: 'utf8',
    env: { ...process.env, PATH: `${slashed}/bin${path.delimiter}${process.env.PATH}`, STUB: slashed, GH_TOKEN: 'none', REPO: 'owner/repo' },
  });
  assert.equal(r.status, 0, `the prune ran: ${r.stderr}\n${r.stdout}`);
  return fs.readFileSync(path.join(dir, 'deleted'), 'utf8').split('\n').filter(Boolean).map(Number).sort((a, b) => a - b);
}

test('the cache prune keeps the copy of a cache that was used last, so main keeps what its runs restore', (t) => {
  const main = 'refs/heads/main';
  const day = (d, h = 0) => `2026-12-${String(d).padStart(2, '0')}T${String(h).padStart(2, '0')}:00:00Z`;
  const lockA = 'a'.repeat(64);
  const lockB = 'b'.repeat(64);
  const rows = [
    // A lock file reverted: the old key is restored again after the change that renamed it (used on
    // the 5th), the newer copy, from the change, is stale (never used since the 3rd).
    { id: 11, ref: main, key: `v0-rust-geom-test-dev-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(5, 10) },
    { id: 12, ref: main, key: `v0-rust-geom-test-dev-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(3) },
    // Two main runs that overlap, each saving its own: the later one was never restored.
    { id: 21, ref: main, key: `v0-rust-suite-debug-Linux-x64-6b718e30-446aa2a5`, created_at: day(4, 1), last_accessed_at: day(4, 5) },
    { id: 22, ref: main, key: `v0-rust-suite-debug-Linux-x64-6b718e30-0bf65734`, created_at: day(4, 2), last_accessed_at: day(4, 2) },
    // The ordinary case: a lock file changed, the new copy is the newer and the one restored since.
    { id: 61, ref: main, key: `v0-rust-wasm-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(2) },
    { id: 62, ref: main, key: `v0-rust-wasm-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(6) },
    // A cache that stays alone, and one with the same words in another cache's name.
    { id: 31, ref: main, key: 'v0-rust-checklist-kernel-92e610edf-1.99.0-Linux-arm64', created_at: day(2), last_accessed_at: day(2) },
    { id: 32, ref: main, key: 'v0-rust-checklist-1.99.0-Linux-arm64', created_at: day(2), last_accessed_at: day(2) },
    // Pull requests: one open (7), one closed (9).
    { id: 41, ref: 'refs/pull/7/merge', key: 'v0-rust-test-Linux-x64-7ab00156-c840ecbf', created_at: day(4), last_accessed_at: day(4) },
    { id: 42, ref: 'refs/pull/9/merge', key: 'v0-rust-test-Linux-x64-7ab00156-c840ecbf', created_at: day(4), last_accessed_at: day(4) },
    // Another branch's copy is not main's to prune.
    { id: 51, ref: 'refs/heads/other', key: `v0-rust-geom-test-dev-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(1) },
  ];
  assert.deepEqual(prune(t, rows, [7]), [12, 22, 42, 61]);
});

test("the cache prune deletes main's old copy of each cache that a change to a lock file renames, and keeps the new", async (t) => {
  // The prune's own script for a key's name (the key without its hashes).
  const run = Object.values(parsed('cache-prune.yml').jobs).flatMap((job) => job.steps).map((s) => s.run ?? '').join('\n');
  const script = run.match(/\| sed -E '([^']+)'\)"/)?.[1];
  assert.ok(script, 'cache-prune.yml names each key with sed -E');
  // From a file, so that no shell's or runtime's rewriting of an argument (braces, brackets) touches it;
  // one line a key, so that one run of it names every key.
  const scriptFile = path.join(os.tmpdir(), `caches-prune-${process.pid}.sed`);
  fs.writeFileSync(scriptFile, `${script}\n`);
  t.after(() => fs.rmSync(scriptFile, { force: true }));
  const namesOf = (keys) => {
    const r = spawnSync('sed', ['-E', '-f', scriptFile], { input: `${keys.join('\n')}\n`, encoding: 'utf8' });
    assert.equal(r.status, 0, `sed: ${r.stderr}`);
    return r.stdout.split('\n').slice(0, -1);
  };
  // Each such cache as it is named before a change to its workspace's lock file and after it: the run
  // after the change restored the old key, then saved the new one, which is the one used last.
  const caches = renamed();
  const keys = [];
  for (const cache of caches) {
    const env = { ...cache.doc.env, ...cache.job.env, ...cache.step.env };
    const arch = /arm/.test(cache.job['runs-on']) ? 'arm64' : 'x64';
    keys.push(
      `${await evaluate(nameText(cache), { env })}-Linux-${arch}`,
      `${await evaluate(nameText(cache), { env, edited: [lockOf(cache)] })}-Linux-${arch}`,
    );
  }
  const names = namesOf(keys);
  assert.equal(names.length, keys.length);
  const rows = [];
  caches.forEach((cache, i) => {
    const label = `the ${cache.file}'s job ${cache.name}`;
    assert.notEqual(keys[2 * i], keys[2 * i + 1], `${label}: a change to ${lockOf(cache)} renames it`);
    assert.equal(names[2 * i], names[2 * i + 1], `${label}: its key before and after a change to ${lockOf(cache)} is one cache to the prune`);
    rows.push(
      { id: 1000 + 2 * i, ref: 'refs/heads/main', key: keys[2 * i], created_at: '2026-12-01T00:00:00Z', last_accessed_at: '2026-12-02T00:00:00Z' },
      { id: 1001 + 2 * i, ref: 'refs/heads/main', key: keys[2 * i + 1], created_at: '2026-12-03T00:00:00Z', last_accessed_at: '2026-12-04T00:00:00Z' },
    );
  });
  const deleted = new Set(prune(t, rows));
  // Each name keeps one copy, the new one; the jobs that share a cache share its name.
  const nameOf = new Map(rows.map((r, i) => [r.id, names[i]]));
  const distinct = new Set(nameOf.values());
  assert.ok(distinct.size >= 20 && distinct.size < rows.length / 2, 'the caches have their names');
  for (const name of distinct) {
    const kept = rows.filter((r) => nameOf.get(r.id) === name && !deleted.has(r.id));
    assert.equal(kept.length, 1, `one copy of ${name} stays`);
    assert.equal(kept[0].last_accessed_at, '2026-12-04T00:00:00Z', `the copy of ${name} that stays is the new one`);
  }
});
