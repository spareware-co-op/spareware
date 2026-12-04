// The build caches of every workflow (issues #1501 and #1529); the job rust-plan of construct-server.yml
// runs these tests on a change to the server, and caches-test.yml on a change to any other workflow
// (so a change to a kernel workflow starts no Construct server job). GitHub keeps 10 GB of caches for
// the whole repository and evicts the least recently used beyond that, so a cache step is saved by a
// push to main alone (a pull request restores main's), by one part where the parts of a matrix name one
// cache (and only if it built something), and each engine's browser sections (the job `sections` of construct-server.yml) restore the
// cache their checklist job saves, which builds the same release server on the same ARM machine, and
// save none of their own.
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
// in its key, the same text in every job that shares the cache; the toolchain and settings files are
// those of the folders a build runs in and above it, which rustup and cargo read, and no others). The
// test of the rename is the proof, for every such cache of every workflow: a change to any of those
// files renames it, one to a source file or to a file no build of the cache reads renames none. A name
// reads the workflow's own values alone, never a run's (its id, its runner). The test of the prune
// holds that main's old copy of a renamed cache is deleted, and the newest copy and the copies used in
// the last 24 hours kept (cache-prune.yml). The test of the settings holds the settings each build sees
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
import picomatch from 'picomatch';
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
// What a cache's name may read: what the workflow holds (`env`, the matrix's values) or has computed
// before the cache (`steps`, `needs`). Anything of the run itself (`github.run_id`, `runner`,
// `strategy.job-index`) would give every run a name of its own, which no later run restores.
const NAME_CONTEXTS = ['env', 'matrix', 'steps', 'needs'];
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

// What the contexts hold, for a name or a condition: only what the caller gives (a context given as
// `{}` is empty, as `steps` is in a run before its steps have run), and a template that reads a
// context the caller does not give is refused, as `github` is where a name is made.
function contexts(given) {
  const dictionary = new data.Dictionary();
  for (const name of CONTEXTS) dictionary.add(name, JSON.parse(JSON.stringify(given[name] ?? {}), data.reviver));
  return dictionary;
}

function lex(expression) {
  const lexed = new Lexer(expression).lex();
  assert.equal(lexed.err, undefined, `${expression} is lexed`);
  return lexed.tokens;
}

function read(expression) {
  return new Parser(lex(expression), CONTEXTS, [HASH_FILES]).parse();
}

// The contexts an expression reads: each name that starts a reference (not a property after a dot,
// not a function's name, not a word inside a string, which the lexer keeps with its quotes).
function contextsRead(expression) {
  const tokens = lex(expression);
  return tokens
    .filter((t, i) => CONTEXTS.includes(t.lexeme.toLowerCase()) && tokens[i - 1]?.lexeme !== '.' && tokens[i + 1]?.lexeme !== '(')
    .map((t) => t.lexeme.toLowerCase());
}

// The contexts that a cache's name, as the workflow writes it, reads of the run itself.
const ownToTheRun = (text) => pieces(text).flatMap((p) => (p.expression === undefined ? [] : contextsRead(p.expression))).filter((c) => !NAME_CONTEXTS.includes(c));

// The template as GitHub renders it, with `hashFiles` answered by `digest(patterns)`.
function render(template, given, digest = () => assert.fail('this template names no hashFiles')) {
  const functions = new Map([['hashfiles', { ...HASH_FILES, call: (...args) => new data.StringData(digest(args.map((a) => a.coerceString()))) }]]);
  const dictionary = contexts(given);
  return pieces(template).map((p) => {
    if (p.text !== undefined) return p.text;
    for (const context of contextsRead(p.expression)) assert.ok(context in given, `${context} is not given where ${template} is made`);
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
// values; the steps' and the jobs' it needs are empty) and nothing of the run itself, so a name that
// reads `github`, `runner` or `strategy` is refused. `hashFiles` is answered over the checkout, whose
// `edited` files are changed and `added` files new.
async function evaluate(template, { env = {}, matrix = {}, edited = [], added = [], globs = [] } = {}) {
  const wanted = new Map();
  const given = { env, matrix, steps: {}, needs: {} };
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

// Whether a leg has everything an `exclude` entry names (GitHub excludes a leg that matches an entry in
// part, an object by the keys it names).
const matchesPart = (leg, entry) => Object.entries(entry).every(([key, value]) => (value !== null && typeof value === 'object' ? matchesPart(leg[key] ?? {}, value) : leg[key] === value));

// The values a job's matrix takes: its axes crossed less the `exclude` entries' legs, and each
// `include` alone (a matrix that a `fromJSON` gives is not known here: one run with nothing in it).
function matrixCombos(job) {
  const matrix = job.strategy?.matrix;
  if (!matrix || typeof matrix !== 'object') return [{}];
  const { include = [], exclude = [], ...axes } = matrix;
  // With no axis a matrix is its `include` entries alone, as GitHub runs it.
  let combos = Object.values(axes).some(Array.isArray) ? [{}] : [];
  for (const [axis, values] of Object.entries(axes)) {
    if (Array.isArray(values)) combos = combos.flatMap((c) => values.map((v) => ({ ...c, [axis]: v })));
  }
  if (Array.isArray(exclude)) combos = combos.filter((leg) => !exclude.some((entry) => matchesPart(leg, entry)));
  if (Array.isArray(include)) combos.push(...include);
  assert.ok(combos.length <= 2000, 'a matrix this test can cross');
  return combos.length ? combos : [{}];
}

// The `strategy` context of the part at `index` of `total` parts (in the order the matrix lists them).
const strategyOf = (index, total) => ({ 'job-index': index, 'job-total': total });

// The steps whose outputs a `save-if` reads, each with the output as a part that built something leaves it
// (`built: 'true'`): what a test of which parts save asks of the parts that built.
const builtSteps = (saveIf) => {
  const steps = {};
  for (const m of String(saveIf).matchAll(/steps\.([\w-]+)\.outputs\.(\w+)/g)) (steps[m[1]] ??= { outputs: {} }).outputs[m[2]] = 'true';
  return steps;
};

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
      const parts = matrixCombos(job);
      for (const [index, matrix] of parts.entries()) {
        const saves = render(String(saveIf), { github, matrix, env: doc.env, strategy: strategyOf(index, parts.length), steps: builtSteps(saveIf) }).toLowerCase() === 'true';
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

test('the parts of a matrix that name one cache save it once on a push to main, not each of them', () => {
  const push = { event_name: 'push', ref: 'refs/heads/main', ref_name: 'main' };
  let checked = 0;
  const found = [];
  for (const { file, doc, name, job, step } of allCaches) {
    const saveIf = step.with?.['save-if'];
    if (saveIf === false) continue;
    const parts = matrixCombos(job);
    const env = { ...doc.env, ...job.env, ...step.env };
    // Each part's cache as GitHub names it: the key (a hash of files as its globs, which fix the
    // files) and the runner it runs on, which rust-cache puts in the name.
    const saving = new Map();
    for (const [index, matrix] of parts.entries()) {
      const named = render(nameText({ name, step }), { env, matrix, steps: {}, needs: {} }, (patterns) => patterns.join(','));
      const runner = render(String(job['runs-on']), { matrix, github: push, needs: {}, vars: {}, inputs: {} });
      const saves = render(String(saveIf), { github: push, matrix, env: doc.env, strategy: strategyOf(index, parts.length), steps: builtSteps(saveIf) }).toLowerCase() === 'true';
      if (saves) saving.set(`${named} on ${runner}`, [...(saving.get(`${named} on ${runner}`) ?? []), index]);
    }
    for (const [cache, indexes] of saving) {
      if (indexes.length !== 1) found.push(`the ${file}'s job ${name}: ${indexes.length} parts save ${cache}, where one is enough`);
    }
    if (parts.length > 1) checked++;
  }
  assert.deepEqual(found, []);
  assert.ok(checked >= 10, `the workflows have their matrices of caches (${checked})`);
});

// The step of a job that lists the kernel crates a part builds from what the change reaches (its `SELECTED`):
// it sets `KERNEL_CRATES`, and every step that builds is skipped when that is empty.
const listingOf = (job) => (job.steps ?? []).find((s) => /KERNEL_CRATES=/.test(s.run ?? '') && /\$SELECTED\b/.test(s.run ?? ''));

// A listing step run as the runner runs it: bash with `-eo pipefail`, in the checkout, with the step's
// own `env` (its expressions answered for the part's matrix and for what the job `scope` gives) and
// files for `$GITHUB_ENV` and `$GITHUB_OUTPUT`. Returns the crates it lists and the outputs it writes.
const listings = new Map();
function listed(t, { doc, job }, step, matrix, scope) {
  const given = { env: { ...doc.env, ...job.env }, matrix, needs: { scope: { outputs: scope } }, steps: {} };
  const env = Object.fromEntries(Object.entries(step.env ?? {}).map(([name, value]) => [name, render(String(value), given)]));
  // Parts of one job that give the script the same values (the same share on each target) run it once.
  const key = JSON.stringify([step.run, env]);
  if (!listings.has(key)) listings.set(key, listing(t, step, env));
  return listings.get(key);
}

function listing(t, step, env) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'caches-listing-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const slashed = dir.replaceAll('\\', '/');
  fs.writeFileSync(path.join(dir, 'env'), '');
  fs.writeFileSync(path.join(dir, 'output'), '');
  fs.writeFileSync(path.join(dir, 'step.sh'), step.run);
  const r = spawnSync('bash', ['-eo', 'pipefail', `${slashed}/step.sh`], { cwd: root, encoding: 'utf8', env: { ...process.env, ...env, GITHUB_ENV: `${slashed}/env`, GITHUB_OUTPUT: `${slashed}/output` } });
  assert.equal(r.status, 0, `the listing ran: ${r.stderr}`);
  const written = (name) => Object.fromEntries(fs.readFileSync(path.join(dir, name), 'utf8').split('\n').filter(Boolean).map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)]));
  return { crates: (written('env').KERNEL_CRATES ?? assert.fail('the listing sets KERNEL_CRATES')).trim(), outputs: written('output') };
}

test('a cache is saved on a push to main only by a part that built something: a share the change leaves empty saves none', (t) => {
  // `--changed` can leave the share of a part, the one that saves its cache, without a crate. The part
  // then builds nothing and would save a cache with nothing in it, and a cache already saved under a name
  // is not saved again until the lock files change: so the part saves only when its listing found a
  // crate (a step output, which the post step of the cache reads at its end).
  const push = { event_name: 'push', ref: 'refs/heads/main', ref_name: 'main' };
  const crates = fs.readdirSync(path.join(root, 'projects/engines/geometry/crates'), { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name).sort();
  // Crates a part is given by name, in the matrices; one that none is gives it no share of the 25.
  const named = ['geom-num', 'geom-test', 'geom-bench', 'geom-format', 'geom-fuzz', 'geom-gen'];
  const lone = crates.find((c) => !named.includes(c));
  assert.ok(lone, 'the kernel has a crate no part is given by name');
  const shares = (value) => JSON.stringify(Object.fromEntries(Array.from({ length: 25 }, (_, i) => [String(i + 1), value])));
  const scenarios = {
    'the change reaches a crate that is in no share': { crates: lone, parts: shares('') },
    'the change reaches every crate': { crates: crates.join(' '), parts: shares(crates.join(' ')) },
  };
  const seen = [];
  for (const cache of allCaches) {
    const { file, doc, name, job, step } = cache;
    const listing = listingOf(job);
    if (!listing || step.with?.['save-if'] === false) continue;
    const label = `the ${file}'s job ${name}`;
    assert.ok(listing.id, `${label}: its listing of crates has an id, which its cache's save-if reads`);
    const saveIf = String(step.with['save-if']);
    const parts = matrixCombos(job);
    const outcomes = new Set();
    for (const [index, matrix] of parts.entries()) {
      const strategy = strategyOf(index, parts.length);
      // The parts that save on a push to main when they built something.
      if (render(saveIf, { github: push, matrix, env: doc.env, strategy, steps: { [listing.id]: { outputs: { built: 'true' } } } }).toLowerCase() !== 'true') continue;
      for (const [what, scope] of Object.entries(scenarios)) {
        const ran = listed(t, cache, listing, matrix, scope);
        const saves = render(saveIf, { github: push, matrix, env: doc.env, strategy, steps: { [listing.id]: { outputs: ran.outputs } } }).toLowerCase() === 'true';
        assert.equal(saves, ran.crates !== '', `${label}, part ${JSON.stringify(matrix)}: ${what}, it lists ${ran.crates || 'no crate'} and ${saves ? 'saves' : 'saves nothing'}`);
        outcomes.add(saves);
      }
    }
    assert.deepEqual([...outcomes].sort(), [false, true], `${label}: some part of it saves and some does not, as the changes differ`);
    seen.push(`${file}:${name}`);
  }
  assert.ok(seen.length >= 5, `the jobs whose parts can build nothing (${seen})`);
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
  assert.equal(render("${{ format('native-{0}-{1}', matrix.k <= 40 && 'goldens' || 'num', steps.cpu.outputs.digest) }}-x", { matrix: { k: 41 }, steps: {} }), 'native-num--x');
  assert.equal(render('${{ env.RUST_TOOLCHAIN }}', { env }), '1.99.0');
  // A name reads only what the workflow holds, not a value of the run: a run's id at its end, or the
  // runner or the part's place in the matrix, would be a name no later run restores. The package reads
  // the reference wherever it is (in a function's argument, an index, a condition).
  for (const own of ['github.run_id', "format('{0}', github.run_id)", "github['run_id']", 'runner.os', 'strategy.job-index', "matrix.k == 1 && github.sha || 'x'"]) {
    assert.throws(() => render(`k-\${{ ${own} }}`, { env, matrix: { k: 1 } }), /is not given where/, `${own} in a name is refused`);
    await assert.rejects(evaluate(`k-\${{ env.RUST_TOOLCHAIN }}-\${{ ${own} }}`, { env }), /is not given where/, `${own} at the end of a name is refused`);
  }
  assert.deepEqual(ownToTheRun("k-${{ env.RUST_TOOLCHAIN }}-${{ matrix.github }}-${{ format('github {0}', steps.x.outputs.y) }}-${{ needs.scope.outputs.z }}"), []);
  assert.deepEqual(ownToTheRun("k-${{ github.run_id }}-${{ hashFiles('a') }}-${{ runner.arch }}"), ['github', 'runner']);
  // A name that holds a hash of files holds the hash GitHub's own hashFiles gives.
  const one = await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}");
  assert.match(one, /^[0-9a-f]{64}$/);
  assert.equal(await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}"), one);
  assert.notEqual(await evaluate("${{ hashFiles('Cargo.lock', '**/rust-toolchain.toml') }}", { edited: ['Cargo.lock'] }), one);
  assert.equal(await evaluate("${{ hashFiles('no/such/Cargo.lock') }}"), '');
  assert.throws(() => render('${{ env.NOT_SET }}', { env }), /env\.NOT_SET is set/);
});

test("no cache's name reads a value of the run itself: its id, its runner, or its place in the matrix", () => {
  assert.ok(allCaches.length > 40, 'the workflows have their caches');
  for (const cache of allCaches) {
    assert.deepEqual(ownToTheRun(nameText(cache)), [], `the ${cache.file}'s job ${cache.name} names its cache from the workflow's own values alone`);
  }
  // A run's id added to a real cache's key is seen, whichever input holds the name.
  for (const cache of renamed().slice(0, 3)) {
    const field = cache.step.with['shared-key'] ? 'shared-key' : 'key';
    const planted = { ...cache, step: { ...cache.step, with: { ...cache.step.with, [field]: `${cache.step.with[field]}-\${{ github.run_id }}` } } };
    assert.deepEqual(ownToTheRun(nameText(planted)), ['github'], `a run's id at the end of the ${field} of ${cache.file}'s job ${cache.name} is seen`);
  }
});

// The lock file of a cache's first workspace.
const lockOf =(cache) => path.posix.join(workspaceDirs(cache.step)[0], 'Cargo.lock');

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
    // file whose change renames the name). Every glob takes some file of the checkout that holds each
    // file a build may read (so one that names a file not there yet, in a folder above a workspace,
    // takes the empty file this test puts there), and none is a typing slip that drops out of the hash.
    const taken = new Set();
    for (const glob of new Set(globs)) {
      const files = await matched(glob);
      assert.ok(files.length > 0, `${label}: the glob ${glob} matches a file a build may read`);
      files.forEach((f) => taken.add(f));
    }
    // Each file the cache's workspaces are built from is taken: a lock file, a manifest, each member's
    // manifest, and the toolchain and cargo settings files of every folder from the workspace up, which
    // may not be there yet (a file added later renames the cache as one changed does).
    const built = [...new Set(workspaceDirs(cache.step).flatMap(builtFrom))];
    assert.ok(built.length >= 3, `${label}: has files to hash`);
    for (const file of built) assert.ok(taken.has(file), `${label}: its globs take ${file}, so a change to it renames the cache`);
    // And of those kinds of file no other: a lock file, a manifest, a toolchain or a cargo settings
    // file that no build of the workspaces reads (geom-solidcore's `.cargo/config.toml` is read by the
    // builds that run in that folder, not by one that runs in the root) renames the cache for nothing.
    for (const file of taken) if (isInput(file)) assert.ok(built.includes(file), `${label}: its globs take ${file}, which no build of its workspaces reads, so a change to it renames the cache for nothing`);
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

// Whether a step runs cargo, rustup or rustc, or a script of the server's that does.
const runsCargo = (step) => /\b(cargo|rustup|rustc)\b|bash scripts\//.test(step.run ?? '');
const changesFolder = (line) => /(^|[\s;&|(])(cd|pushd)\s/.test(line);
const intoTemp = (line) => /(^|[\s;&|(])(cd|pushd)\s+"?\$RUNNER_TEMP\b/.test(line);
// The lines of a step that take cargo out of the root: judged on the step as a whole, since a `cd` on
// one line and `cargo` on the next builds there, as a `cd` and `cargo` on one line do. Only a step that
// runs no cargo may change folder as it likes, and one that runs cargo only into the runner's temporary
// folder, which is outside the checkout.
const wandering = (step) => (runsCargo(step) ? (step.run ?? '').split('\n').filter((line) => changesFolder(line) && !intoTemp(line)) : []);

test("the builds of a cache run in the folders of its workspaces, which is why its name hashes the settings files of those folders and above and no others", () => {
  // cargo reads `.cargo/config.toml` and rustup `rust-toolchain.toml` in the folder a command runs in
  // and in each folder above it, and in no other (the Cargo Book's "Configuration" and the rustup
  // book's "Overrides"). So the names hash those of the workspaces' folders and above, and only while
  // each job runs its cargo and rustup commands there: in the root for a cache of the root workspace
  // (no step of it has a `working-directory`, and a step that runs cargo has no `cd` or `pushd` into
  // another folder of the checkout, on any of its lines).
  // The guard sees a step as a whole: each of these builds in another folder, and is refused.
  const plants = {
    'a cd, and cargo on the next line': 'cd projects/engines/geometry\ncargo clippy --locked',
    'a pushd, and cargo on the next line': 'pushd projects/engines/geometry\ncargo test --locked',
    'cargo before the cd, and a script after': 'cargo fmt --check\ncd projects/server\nbash scripts/run-checklist.sh',
    'a subshell': '(cd projects/engines/geometry && cargo test --locked)',
    'a cd up a folder': 'cd ..\nrustup show',
  };
  for (const [what, run] of Object.entries(plants)) assert.notDeepEqual(wandering({ run }), [], `a step with ${what} is refused`);
  for (const run of ['cd "$RUNNER_TEMP"\ncargo install --locked x', 'cargo build --locked\ncd "$RUNNER_TEMP" && ls', 'cd projects/engines/geometry\nls', 'cargo test --locked']) assert.deepEqual(wandering({ run }), [], `${run} is let through`);
  let checked = 0;
  for (const cache of renamed()) {
    const label = `the ${cache.file}'s job ${cache.name}`;
    const dirs = workspaceDirs(cache.step);
    const defaults = [cache.doc.defaults?.run?.['working-directory'], cache.job.defaults?.run?.['working-directory']].filter(Boolean);
    for (const dir of defaults.map((d) => path.posix.normalize(d))) assert.ok(dirs.includes(dir), `${label}: runs its steps in ${dir}, which is not one of its workspaces ${dirs}`);
    for (const step of cache.job.steps) {
      const at = step['working-directory'];
      if (at && runsCargo(step)) assert.ok(dirs.includes(path.posix.normalize(at)), `${label}: runs ${step.name ?? step.run} in ${at}, which is not one of its workspaces ${dirs}`);
      if (dirs.join() === '.') assert.deepEqual(wandering(step).map((line) => line.trim()), [], `${label}: the step ${step.name ?? step.run} runs cargo and goes into another folder of the checkout`);
    }
    if (dirs.join() === '.') {
      assert.deepEqual([...defaults, ...cache.job.steps.map((s) => s['working-directory']).filter(Boolean)], [], `${label}: builds from the root, with no working-directory`);
    }
    checked++;
  }
  assert.ok(checked >= 33, `the workflows have their ${checked} caches that leave out the environment hash`);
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
  // The prune's own words: it keeps the newest copy and the ones a run restored in the last 24 hours,
  // and a key's hashes are 8 digits.
  assert.match(old, /newest copy of each name by `created_at`/, '32.90 says the prune keeps the newest copy');
  assert.match(old, /last 24 hours \(`last_accessed_at`/, '32.90 says the prune keeps the copies used in the last 24 hours');
  assert.doesNotMatch(record, /40-digit/, '32.90 has no 40-digit hash');
  // And what runs these tests: the workflow of their own, which starts no server job.
  assert.match(record, /`caches-test\.yml` runs the test on a change to any workflow other than `construct-server\.yml`'s, one written later too/, '32.90 names the workflow that runs the tests');
});

// Whether a workflow's `paths` start it for a changed file, as GitHub reads them: the patterns in order,
// one with a `!` taking out the files it matches that the ones before it put in.
const startedBy = (paths, file) => paths.reduce((on, pattern) => {
  const negative = pattern.startsWith('!');
  return picomatch(negative ? pattern.slice(1) : pattern)(file) ? !negative : on;
}, false);

test('these tests run in the job rust-plan on a change to the server, and in caches-test.yml on a change to any other workflow, which starts no server job', () => {
  const runsThis = (job) => (job.steps ?? []).some((s) => /^node --test (\S+ )*caches\.test\.mjs( |$)/m.test(s.run ?? ''));
  const plan = workflow.jobs['rust-plan'];
  assert.equal(plan.if, undefined);
  assert.ok(runsThis(plan), 'a step of rust-plan runs caches.test.mjs');
  const own = parsed('caches-test.yml');
  assert.ok(Object.values(own.jobs).some(runsThis), 'caches-test.yml runs caches.test.mjs');
  const FLOWS = '.github/workflows';
  const FOLDER = 'projects/spare-construct/server/tests/browser';
  // What the test reads or runs on: the decision's words, itself, the module it imports and the
  // packages it installs.
  const mine = ['caches.test.mjs', 'select.mjs', 'package.json', 'package-lock.json'].map((f) => `${FOLDER}/${f}`);
  const others = fs.readdirSync(here, { withFileTypes: true }).filter((e) => e.isFile()).map((e) => `${FOLDER}/${e.name}`).filter((f) => !mine.includes(f));
  assert.ok(others.length >= 5, 'the test folder holds the other files of the Construct server');
  for (const event of ['pull_request', 'push']) {
    const paths = (own.on ?? own[true])[event].paths;
    const starts = (file) => startedBy(paths, file);
    // Any workflow starts it, one written after this test as well: the test reads each workflow's
    // rust-cache steps, so a new one that holds a cache has to be read on the day it lands, not
    // when someone adds its name to a list.
    for (const flow of [...workflowFiles, 'a-workflow-not-written-yet.yml']) {
      if (flow !== 'construct-server.yml') assert.ok(starts(`${FLOWS}/${flow}`), `a change to ${flow} runs caches-test.yml on a ${event}`);
    }
    for (const watched of ['projects/engines/geometry/architecture/32-decisions.md', ...mine]) {
      assert.ok(starts(watched), `a change to ${watched} runs caches-test.yml on a ${event}`);
    }
    // The Construct server's own jobs start on a change to construct-server.yml and to the files of
    // the test's folder, and its job rust-plan runs these tests there: so caches-test.yml leaves them
    // out, and they run once. None of the other workflows starts the server's jobs: with such a path,
    // a change to a kernel workflow reaches no crate and no section, so the plan runs everything (the
    // release build on an ARM machine, the licences, the page checks).
    const serverPaths = workflow.on[event].paths;
    for (const file of [`${FLOWS}/construct-server.yml`, ...others]) {
      assert.ok(startedBy(serverPaths, file), `a change to ${file} starts the jobs of construct-server.yml on a ${event}, where rust-plan runs these tests`);
      assert.ok(!starts(file), `a change to ${file} does not start caches-test.yml on a ${event}, which would run the tests twice`);
    }
    for (const flow of workflowFiles.filter((f) => f !== 'construct-server.yml')) {
      assert.ok(!startedBy(serverPaths, `${FLOWS}/${flow}`), `a change to ${flow} does not start the jobs of construct-server.yml on a ${event}`);
    }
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

// cache-prune.yml's script, run as the workflow runs it, on a table of caches, the numbers of the
// pull requests that are open and the time it is: a `gh` that answers from the table (its fields in
// the order the script's own jq asks for them), a `date` that counts from `now` (the script's own
// `24 hours ago`, worked out by the real one) and a record of each cache the script deletes. Returns
// the ids deleted.
function prune(t, rows, { open = [], now = '2026-12-06T03:17:00Z' } = {}) {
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
  fs.writeFileSync(path.join(dir, 'bin/date'), [
    '#!/usr/bin/env bash',
    'args=()',
    'while [ $# -gt 0 ]; do if [ "$1" = "-d" ]; then args+=(-d "$NOW $2"); shift; else args+=("$1"); fi; shift; done',
    'exec /usr/bin/date "${args[@]}"',
    '',
  ].join('\n'), { mode: 0o755 });
  fs.writeFileSync(path.join(dir, 'prune.sh'), script);
  const slashed = dir.replaceAll('\\', '/');
  const r = spawnSync('bash', [`${slashed}/prune.sh`], {
    encoding: 'utf8',
    env: { ...process.env, PATH: `${slashed}/bin${path.delimiter}${process.env.PATH}`, STUB: slashed, NOW: now, GH_TOKEN: 'none', REPO: 'owner/repo' },
  });
  assert.equal(r.status, 0, `the prune ran: ${r.stderr}\n${r.stdout}`);
  return fs.readFileSync(path.join(dir, 'deleted'), 'utf8').split('\n').filter(Boolean).map(Number).sort((a, b) => a - b);
}

// Times for the prune's tests: the prune runs at 03:17 on the 6th (`NOW`), so its 24 hours reach back to
// 03:17 on the 5th.
const NOW = '2026-12-06T03:17:00Z';
const day = (d, h = 0, m = 0) => `2026-12-${String(d).padStart(2, '0')}T${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:00Z`;
const lockA = 'a'.repeat(64);
const lockB = 'b'.repeat(64);
const MAIN = 'refs/heads/main';

test('the cache prune keeps the newest copy of a cache and the copies used in the last 24 hours, and deletes the rest of main', (t) => {
  const rows = [
    // A lock file reverted: the old key is restored again after the change that renamed it (used on
    // the 5th, within the 24 hours), the newer copy, from the change, is stale (not used since the 3rd):
    // both stay, the old for the runs that restore it and the newest as the newest.
    { id: 11, ref: MAIN, key: `v0-rust-geom-test-dev-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(5, 10) },
    { id: 12, ref: MAIN, key: `v0-rust-geom-test-dev-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(3) },
    // Two main runs that overlap, each saving its own: the later one is the newest, and the earlier,
    // used on the 4th, is not used since.
    { id: 21, ref: MAIN, key: 'v0-rust-suite-debug-Linux-x64-6b718e30-446aa2a5', created_at: day(4, 1), last_accessed_at: day(4, 5) },
    { id: 22, ref: MAIN, key: 'v0-rust-suite-debug-Linux-x64-6b718e30-0bf65734', created_at: day(4, 2), last_accessed_at: day(4, 2) },
    // The ordinary case: a lock file changed, the new copy is the newer and the one restored since, the
    // old one is not used within the 24 hours.
    { id: 61, ref: MAIN, key: `v0-rust-wasm-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(2) },
    { id: 62, ref: MAIN, key: `v0-rust-wasm-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(6) },
    // A cache that stays alone, and one with the same words in another cache's name.
    { id: 31, ref: MAIN, key: 'v0-rust-checklist-kernel-92e610edf-1.99.0-Linux-arm64', created_at: day(2), last_accessed_at: day(2) },
    { id: 32, ref: MAIN, key: 'v0-rust-checklist-1.99.0-Linux-arm64', created_at: day(2), last_accessed_at: day(2) },
    // Pull requests: one open (7), one closed (9).
    { id: 41, ref: 'refs/pull/7/merge', key: 'v0-rust-test-Linux-x64-7ab00156-c840ecbf', created_at: day(4), last_accessed_at: day(4) },
    { id: 42, ref: 'refs/pull/9/merge', key: 'v0-rust-test-Linux-x64-7ab00156-c840ecbf', created_at: day(4), last_accessed_at: day(4) },
    // Another branch's copy is not main's to prune.
    { id: 51, ref: 'refs/heads/other', key: `v0-rust-geom-test-dev-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(1) },
  ];
  assert.deepEqual(prune(t, rows, { open: [7] }), [21, 42, 61]);
});

test("the cache prune does not delete main's new copy when a pull request has kept the old copy fresh", (t) => {
  // A lock file changed on the 3rd: main saved the new copy, which no run has restored since (main's
  // next run restores it and updates it). A pull request still on the old lock file restores the old
  // copy, so its `last_accessed_at` is the latest of the two: the prune that went by it deleted the new.
  const rows = [
    { id: 71, ref: MAIN, key: `v0-rust-wasm-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: day(6, 1) },
    { id: 72, ref: MAIN, key: `v0-rust-wasm-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(3) },
  ];
  assert.deepEqual(prune(t, rows, { now: NOW }), [], 'both stay, the old since it was used the same night and the new as the newest');
  // The pull request moves on: nothing restores the old copy for a day, and it goes, the new one stays.
  assert.deepEqual(prune(t, rows, { now: day(7, 3, 17) }), [71]);
  // The old copy used 23 hours 59 minutes before the prune stays, and one used 24 hours 1 minute before
  // goes, with the API's fractions of a second on the time.
  const pair = (cache, id, accessed) => [
    { id, ref: MAIN, key: `v0-rust-${cache}-1.99.0-${lockA}-Linux-x64`, created_at: day(1), last_accessed_at: accessed },
    { id: id + 1, ref: MAIN, key: `v0-rust-${cache}-1.99.0-${lockB}-Linux-x64`, created_at: day(3), last_accessed_at: day(3) },
  ];
  const edges = [...pair('inside', 81, '2026-12-05T03:18:00.123456700Z'), ...pair('outside', 91, '2026-12-05T03:16:00.987654300Z')];
  assert.deepEqual(prune(t, edges, { now: NOW }), [91]);
});

test('the cache prune keeps, of copies created in the same second, the one with the highest id', (t) => {
  const rows = [
    { id: 5, ref: MAIN, key: 'v0-rust-suite-debug-Linux-x64-6b718e30-446aa2a5', created_at: day(4, 1), last_accessed_at: day(4, 1) },
    { id: 9, ref: MAIN, key: 'v0-rust-suite-debug-Linux-x64-6b718e30-0bf65734', created_at: day(4, 1), last_accessed_at: day(4, 1) },
    { id: 7, ref: MAIN, key: 'v0-rust-suite-debug-Linux-x64-6b718e30-d1a2b3c4', created_at: day(4, 1), last_accessed_at: day(4, 1) },
  ];
  assert.deepEqual(prune(t, rows), [5, 7]);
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
  // Caches that differ have names that differ, and ones that are the same cache (the shared ones: one
  // text in every job that shares it) are one name: two caches under one name would have the prune
  // delete one's copy as the old copy of the other.
  assert.equal(distinct.size, new Set(caches.map(nameText)).size, 'each cache the workflows name differently has a name of its own to the prune');
  for (const name of distinct) {
    const kept = rows.filter((r) => nameOf.get(r.id) === name && !deleted.has(r.id));
    assert.equal(kept.length, 1, `one copy of ${name} stays`);
    assert.equal(kept[0].last_accessed_at, '2026-12-04T00:00:00Z', `the copy of ${name} that stays is the new one`);
  }
});
