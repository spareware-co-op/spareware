// The build caches of construct-server.yml (issue #1501); its job rust-plan runs these tests.
// GitHub keeps 10 GB of caches for the whole repository and evicts the least recently used beyond
// that, so every cache step there is saved by a push to main alone, and each engine's browser sections
// (the job `sections`) restore the cache their checklist job saves, which builds the same release
// server on the same ARM machine, and save none of their own.
//
// rust-cache restores a cache only when its name, its paths and the runner are the saver's. Its name
// is `prefix-key`, then `shared-key` (or else `key` and the job's name), then the runner's system and
// architecture, then, only when `add-rust-environment-hash-key` is true, a hash of the environment
// (the version of every installed compiler, the variables whose names start CARGO, CC, CFLAGS, CXX,
// CMAKE or RUST, and any `env-vars` adds) and a hash of the lock files, the manifests and the
// toolchain files; its paths are `workspaces` and the other inputs. identity() below rebuilds the name
// and the paths from the workflow as rust-cache v2.9.3 does (its src/config.ts).
//
// A cache two jobs share is named without the environment hash (so that runners with different
// compilers installed meet under one name: the geometry engine's decision 32.90, held by geom-test's
// tests/queue_wiring.rs), and that leaves out the lock-file hash with it: left alone, the name never
// changes, the job that saves it restores it whole and writes nothing again. So the name carries the
// pinned toolchain and the hash of the lock files, manifests and toolchain files itself (`hashFiles`
// in its key, the same text in every job that uses it). The test of the rename is the proof: a change
// to any of those files renames every such cache, one to a source file renames none. The test of the
// prune holds that main's old copy of a renamed cache is deleted (cache-prune.yml). The test of the
// settings holds the settings each build sees equal, as the environment hash would have.
//
//   node --test caches.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import picomatch from 'picomatch';
import YAML from 'yaml';
import { writeMetadata } from './select.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');
const server = path.resolve(here, '../..');
const workflows = path.join(root, '.github/workflows');
const parsed = (file) => YAML.parse(fs.readFileSync(path.join(workflows, file), 'utf8'));
const workflow = parsed('construct-server.yml');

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

const caches = Object.entries(workflow.jobs).flatMap(([name, job]) =>
  (job.steps ?? []).filter((step) => step.uses?.startsWith(RUST_CACHE)).map((step) => ({ name, job, step })));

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
  const { name, job, step } = cache;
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
  const env = !hashed ? null : Object.entries({ ...TOOLCHAIN_SETS, ...workflow.env, ...job.env, ...step.env })
    .filter(([key, value]) => prefixes.some((p) => key.startsWith(p)) && String(value) !== '')
    .map(([key, value]) => `${key}=${value}`)
    .sort();
  const inputs = Object.fromEntries(Object.entries(given).filter(([key]) => !FOLDED.includes(key)));
  return { name: nameText(cache), workspaces, inputs, runner: job['runs-on'], compiler: toolchains[0].with?.toolchain, env };
}

test('every build cache is saved by a push to main alone; the browser sections save none', () => {
  assert.ok(caches.some((c) => c.name !== 'sections'), 'the workflow has caches');
  for (const { name, step } of caches) {
    const saveIf = step.with?.['save-if'];
    if (name === 'sections') assert.equal(saveIf, false, 'the browser sections save no cache');
    else assert.equal(saveIf, MAIN_PUSH, `the job ${name}'s cache is saved by a push to main alone`);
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

// What GitHub gives a cache's name. A name here is text with three kinds of expression in it, which
// evaluate() reads: a setting of the workflow's `env`, `hashFiles` of quoted globs over the checkout
// (a fresh checkout holds the tracked files), and a choice by the matrix's engine. Any other
// expression stops the test, so none passes unread. Written here, not taken from a package: the
// package that reads GitHub's expressions is not in this folder's lock file, and these three forms
// are all a name uses.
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
const matches = new Map();
const contents = new Map();
// `edited` files have one more line, and `added` files are empty files the checkout does not have.
function hashFiles(patterns, edited, added) {
  const key = patterns.join('\0');
  if (!matches.has(key)) {
    const isMatch = picomatch(patterns, { dot: true });
    matches.set(key, { isMatch, files: tracked().filter((f) => isMatch(f)) });
  }
  const { isMatch, files: present } = matches.get(key);
  const files = [...present, ...[...added].filter((f) => isMatch(f) && !present.includes(f))].sort();
  if (!files.length) return '';
  // As GitHub's: each file's SHA-256, then the SHA-256 of those, in the order of the paths.
  const all = crypto.createHash('sha256');
  for (const file of files) {
    if (!contents.has(file)) contents.set(file, added.has(file) ? Buffer.alloc(0) : fs.readFileSync(path.join(root, file)));
    const each = crypto.createHash('sha256').update(contents.get(file));
    if (edited.has(file)) each.update('\nedited');
    all.update(each.digest());
  }
  return all.digest('hex');
}
function evaluate(text, { env = {}, matrix = {}, edited = new Set(), added = new Set(), globs = [] } = {}) {
  return String(text).replace(/\$\{\{\s*([^}]*?)\s*\}\}/g, (_, expression) => {
    let m;
    if ((m = expression.match(/^env\.(\w+)$/))) {
      assert.ok(m[1] in env, `${expression} is set where the name is made`);
      return String(env[m[1]]);
    }
    if ((m = expression.match(/^hashFiles\(\s*('[^']*'(?:\s*,\s*'[^']*')*)\s*\)$/))) {
      const patterns = [...m[1].matchAll(/'([^']*)'/g)].map((x) => x[1]);
      globs.push(...patterns);
      return hashFiles(patterns, edited, added);
    }
    if ((m = expression.match(/^matrix\.(\w+) == '([^']*)' && '([^']*)' \|\| '([^']*)'$/))) return matrix[m[1]] === m[2] ? m[3] : m[4];
    if ((m = expression.match(/^matrix\.(\w+)$/))) return String(matrix[m[1]]);
    throw new Error(`this test does not read the expression \${{ ${expression} }}`);
  });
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

// The shared caches (a `shared-key`, in any workflow) and every cache of this workflow that leaves
// the environment hash out. Other workflows' caches named by `key` are not here (issue #1501 is
// this file's).
function renamed() {
  const found = [];
  for (const file of fs.readdirSync(workflows).filter((f) => f.endsWith('.yml')).sort()) {
    const doc = file === 'construct-server.yml' ? workflow : parsed(file);
    for (const [name, job] of Object.entries(doc.jobs ?? {})) {
      for (const step of job.steps ?? []) {
        if (!step.uses?.startsWith(RUST_CACHE)) continue;
        const unhashed = String(step.with?.['add-rust-environment-hash-key'] ?? 'true') === 'false';
        if (unhashed && (step.with?.['shared-key'] || file === 'construct-server.yml')) found.push({ file, doc, name, job, step });
      }
    }
  }
  return found;
}

test('a change to a lock file, a manifest or a toolchain file renames every cache that leaves out the environment hash, and a change to a source file does not', () => {
  const all = renamed();
  // The four shared caches and the two other caches of this workflow are all here.
  const prefixes = new Set(all.map((c) => nameText(c).replace(/^v0-rust-/, '').replace(/-\$\{\{.*$/, '')));
  for (const want of ['geom-test-dev', 'geom-test-release-tests', 'checklist-default', 'checklist-kernel', 'server-kernel', 'solidcore-browser']) {
    assert.ok([...prefixes].some((p) => p.startsWith(want)), `a cache is named ${want}-...`);
  }
  const source = tracked().find((f) => f.endsWith('.rs'));
  const notes = tracked().find((f) => f.endsWith('.md'));
  for (const cache of all) {
    const label = `the ${cache.file}'s job ${cache.name}`;
    const env = { ...cache.doc.env, ...cache.job.env, ...cache.step.env };
    const globs = [];
    const named = (extra = {}) => evaluate(nameText(cache), { env: { ...env, ...extra.env }, edited: new Set(extra.edited ?? []), added: new Set(extra.added ?? []), globs });
    const base = named();
    // Every glob matches something, so none is a typing slip that drops out of the hash.
    for (const glob of new Set(globs)) {
      const isMatch = picomatch(glob, { dot: true });
      assert.ok(tracked().some((f) => isMatch(f)), `${label}: the glob ${glob} matches a tracked file`);
    }
    assert.ok(globs.length > 0, `${label} hashes files in its name`);
    // The pinned compiler.
    assert.notEqual(named({ env: { RUST_TOOLCHAIN: '0.0.0' } }), base, `${label}: a change of the toolchain renames it`);
    // Each file the cache's workspaces are built from, changed, or added where there is none.
    const built = [...new Set(workspaceDirs(cache.step).flatMap(builtFrom))];
    assert.ok(built.length >= 3, `${label}: has files to hash`);
    for (const file of built) {
      if (isTracked(file)) assert.notEqual(named({ edited: [file] }), base, `${label}: a change to ${file} renames it`);
      else assert.notEqual(named({ added: [file] }), base, `${label}: a new ${file} renames it`);
    }
    // And nothing else: a source file or a note changes no name, or no cache would be reused.
    assert.equal(named({ edited: [source] }), base, `${label}: a change to ${source} leaves its name`);
    assert.equal(named({ edited: [notes] }), base, `${label}: a change to ${notes} leaves its name`);
  }
});

test('the job rust-plan runs these tests on every run of the workflow', () => {
  const plan = workflow.jobs['rust-plan'];
  assert.equal(plan.if, undefined);
  assert.ok(plan.steps.some((s) => /^node --test (\S+ )*caches\.test\.mjs( |$)/m.test(s.run ?? '')), 'a step of rust-plan runs caches.test.mjs');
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
    .map(([key, value]) => [key, evaluate(value, { env: workflow.env, matrix })])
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

test("the cache prune names a shared cache's key without its lock-file hash, so main's old copy of a renamed cache is deleted", (t) => {
  // cache-prune.yml keeps the newest copy of each cache on main, a cache being the key without its
  // hashes; its own `sed` is run here on the keys the caches get.
  const prune = Object.values(parsed('cache-prune.yml').jobs).flatMap((job) => job.steps).map((s) => s.run ?? '').join('\n');
  const script = prune.match(/\| sed -E '([^']+)'\)"/)?.[1];
  assert.ok(script, 'cache-prune.yml names each key with sed -E');
  // From a file, so that no shell's or runtime's rewriting of an argument (braces, brackets) touches it.
  const scriptFile = path.join(os.tmpdir(), `caches-prune-${process.pid}.sed`);
  fs.writeFileSync(scriptFile, `${script}\n`);
  t.after(() => fs.rmSync(scriptFile, { force: true }));
  const named = (key) => {
    const r = spawnSync('sed', ['-E', '-f', scriptFile], { input: key, encoding: 'utf8' });
    assert.equal(r.status, 0, `sed: ${r.stderr}`);
    return r.stdout;
  };
  // What rust-cache itself ends a key with, with the environment hash: two 40-digit hashes.
  const sha1 = (s) => crypto.createHash('sha1').update(s).digest('hex');
  assert.equal(named(`v0-rust-suite-debug-Linux-x64-${sha1('env')}-${sha1('lock')}`), 'v0-rust-suite-debug-Linux-x64');
  const all = renamed();
  const keyOf = (cache, edited = []) => {
    const env = { ...cache.doc.env, ...cache.job.env, ...cache.step.env };
    const arch = /arm/.test(cache.job['runs-on']) ? 'arm64' : 'x64';
    return `${evaluate(nameText(cache), { env, edited: new Set(edited) })}-Linux-${arch}`;
  };
  for (const cache of all) {
    const label = `the ${cache.file}'s job ${cache.name}`;
    const lock = path.posix.join(workspaceDirs(cache.step)[0], 'Cargo.lock');
    const [before, after] = [keyOf(cache), keyOf(cache, [lock])];
    assert.notEqual(before, after, `${label}: a change to ${lock} renames it`);
    assert.equal(named(before), named(after), `${label}: its key before and after a change to ${lock} is one cache to the prune`);
  }
  // Caches of different names stay different ones, and the jobs that share a name stay one.
  assert.equal(new Set(all.map((c) => named(keyOf(c)))).size, new Set(all.map((c) => nameText(c))).size);
});
