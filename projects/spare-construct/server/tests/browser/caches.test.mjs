// The build caches of construct-server.yml (issue #1501); its job rust-plan runs these tests.
// GitHub keeps 10 GB of caches for the whole repository and evicts the least recently used beyond
// that, so every cache step there is saved by a push to main alone, and each engine's browser sections
// (the job `sections`) restore the cache their checklist job saves, which builds the same release
// server on the same ARM machine, and save none of their own.
//
// rust-cache restores a cache only when these are the saver's: its name (`prefix-key`, then
// `shared-key`, or else `key` and the job's name), its paths (`workspaces` and the other inputs), the
// runner, the compiler, and, unless `add-rust-environment-hash-key` is false, the environment
// variables it hashes (names starting CARGO, CC, CFLAGS, CXX, CMAKE or RUST, and any `env-vars`
// adds). identity() below rebuilds them from the workflow as rust-cache v2.9.3 does (its
// src/config.ts). A cache two jobs share is named without that hash (the geometry engine's decision
// 32.90, held by geom-test's tests/queue_wiring.rs).
//
//   node --test caches.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import YAML from 'yaml';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');
const server = path.resolve(here, '../..');
const workflow = YAML.parse(fs.readFileSync(path.join(root, '.github/workflows/construct-server.yml'), 'utf8'));

const RUST_CACHE = 'Swatinem/rust-cache@';
const TOOLCHAIN = 'dtolnay/rust-toolchain@';
const MAIN_PUSH = "${{ github.event_name == 'push' && github.ref == 'refs/heads/main' }}";
// Each engine the browser sections run on (scripts/browser-sections-plan.sh), and the checklist job
// that runs the server on it.
const CHECKLIST = { default: 'checklist', kernel: 'checklist-kernel' };
// What the toolchain step writes to the job's environment when the job has not set it (a run's log
// shows both in every later step's environment).
const TOOLCHAIN_SETS = { CARGO_INCREMENTAL: '0', CARGO_TERM_COLOR: 'always' };
// The inputs folded into identity()'s name and paths, or that say only whether a run saves.
const FOLDED = ['save-if', 'prefix-key', 'shared-key', 'key', 'add-job-id-key', 'add-rust-environment-hash-key', 'workspaces'];

const caches = Object.entries(workflow.jobs).flatMap(([name, job]) =>
  (job.steps ?? []).filter((step) => step.uses?.startsWith(RUST_CACHE)).map((step) => ({ name, job, step })));

function identity({ name, job, step }) {
  const given = step.with ?? {};
  const input = (key, otherwise) => String(given[key] ?? otherwise);
  let cacheName = input('prefix-key', 'v0-rust');
  if (given['shared-key']) {
    cacheName += `-${given['shared-key']}`;
  } else {
    if (given.key) cacheName += `-${given.key}`;
    if (input('add-job-id-key', 'true') === 'true') cacheName += `-${name}`;
  }
  const workspaces = input('workspaces', '.').trim().split('\n').map((line) => {
    const [dir, target = 'target'] = line.split('->').map((s) => s.trim());
    return path.posix.join(dir, target);
  });
  const toolchains = job.steps.slice(0, job.steps.indexOf(step)).filter((s) => s.uses?.startsWith(TOOLCHAIN));
  assert.equal(toolchains.length, 1, `the job ${name} sets up its compiler once, before its cache`);
  const prefixes = ['CARGO', 'CC', 'CFLAGS', 'CXX', 'CMAKE', 'RUST', ...input('env-vars', '').split(/\s+/).filter(Boolean)];
  // Without the hash the environment is not in the name at all.
  const hashed = input('add-rust-environment-hash-key', 'true') === 'true';
  const env = !hashed ? null : Object.entries({ ...TOOLCHAIN_SETS, ...workflow.env, ...job.env, ...step.env })
    .filter(([key, value]) => prefixes.some((p) => key.startsWith(p)) && String(value) !== '')
    .map(([key, value]) => `${key}=${value}`)
    .sort();
  const inputs = Object.fromEntries(Object.entries(given).filter(([key]) => !FOLDED.includes(key)));
  return { name: cacheName, workspaces, inputs, runner: job['runs-on'], compiler: toolchains[0].with?.toolchain, env };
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
    assert.deepEqual(identity(mine[0]), identity(theirs[0]), `the ${engine} engine's sections restore the job ${from}'s cache`);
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
  for (const [engine, from] of Object.entries(CHECKLIST)) {
    const runs = (job) => job.steps.map((s) => s.run ?? '').join('\n');
    assert.match(runs(workflow.jobs[from]), /^bash scripts\/run-checklist\.sh$/m, `the job ${from} builds the server`);
    const kernelPackage = /^bash scripts\/build-shapes-kernel\.sh$/m;
    assert.equal(kernelPackage.test(runs(workflow.jobs[from])), engine === 'kernel', `the job ${from} builds the kernel's package`);
  }
  // The shared caches are named without the environment, so the cargo settings each build sees are
  // held equal here: a CARGO_ setting only one job had would restore a build the other cannot use.
  const cargoEnv = (job, step) => Object.entries({ ...TOOLCHAIN_SETS, ...workflow.env, ...job.env, ...step.env })
    .filter(([key]) => key.startsWith('CARGO'))
    .map(([key, value]) => `${key}=${value}`)
    .sort();
  for (const from of Object.values(CHECKLIST)) {
    const job = workflow.jobs[from];
    const step = job.steps.find((s) => /^bash scripts\/run-checklist\.sh$/m.test(s.run ?? ''));
    assert.deepEqual(cargoEnv(job, step), cargoEnv(workflow.jobs.sections, sections), `the job ${from} builds with the sections' cargo settings`);
  }
});
