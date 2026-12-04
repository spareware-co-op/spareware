// The tests of rust_targets.mjs, which chooses the crates whose clippy and tests a change runs:
// `node --test rust_targets.test.mjs` (Node's own test runner). The workflow's job `rust-plan` runs
// them before it plans, with the crates' metadata in RUST_TARGETS_METADATA; without it they run
// cargo metadata themselves (select.mjs --write-metadata).
//
// RUST_TARGETS_UNDER_TEST=<path> runs them against another copy of rust_targets.mjs (a changed one, to
// show a test fails there); by default they test the rust_targets.mjs beside this file.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import YAML from 'yaml';
import { writeMetadata } from './select.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const modPath = path.resolve(here, process.env.RUST_TARGETS_UNDER_TEST ?? './rust_targets.mjs');
const mod = await import(pathToFileURL(modPath).href);
const root = path.resolve(here, '../../../../..');
const C = 'projects/spare-construct/';
const B = `${C}server/tests/browser/`;

// A made-up repository: Construct's crates as [name, deps, devDeps], the server, the kernel's package,
// the kit, its services and solidcore, shaped as the real ones are.
const at = (name) => (name.includes('/') ? name : `${C}crates/${name}/`);
const crate = (name, deps = [], devDeps = []) => ({ name, dir: at(name), deps: deps.map(at), devDeps: devDeps.map(at), buildScript: null });
const KIT = 'projects/kit/crates/kit-core/';
const SOLIDCORE = 'projects/engines/geometry/geom-solidcore/';
const crates = [
  { name: 'kit-core', dir: KIT, deps: [], devDeps: [], buildScript: null },
  { name: 'kit-store-tikv', dir: 'projects/kit/services/store/', deps: [KIT], devDeps: [], buildScript: null },
  { name: 'kit-accounts', dir: 'projects/kit/services/accounts/', deps: [KIT], devDeps: [], buildScript: null },
  { name: 'geom-solidcore', dir: SOLIDCORE, deps: [], devDeps: [], buildScript: null },
  crate('construct-model', [KIT]),
  crate('construct-params', ['construct-model']),
  crate('construct-slabs', ['construct-params']),
  crate('construct-walls', ['construct-params'], ['construct-slabs']),
  crate('construct-styles', ['construct-params']),
  crate('construct-regen', ['construct-walls', 'construct-styles']),
  crate('construct-api', ['construct-regen']),
  crate('construct-cli', ['construct-api']),
  crate('construct-shapes', ['construct-regen']),
  crate('construct-transport', ['construct-model']),
  crate('construct-doorgen'),
  {
    name: 'spare-server',
    dir: `${C}server/`,
    deps: [`${C}crates/construct-api/`, KIT, 'projects/kit/services/store/', 'projects/kit/services/accounts/', SOLIDCORE],
    devDeps: [],
    buildScript: `${C}server/build.rs`,
  },
  {
    name: 'construct-shapes-kernel',
    dir: `${C}server/shapes-kernel/`,
    deps: [`${C}crates/construct-regen/`, SOLIDCORE],
    devDeps: [`${C}crates/construct-shapes/`],
    buildScript: null,
  },
];
crates.find((c) => c.name === 'construct-styles').buildScript = `${C}crates/construct-styles/build.rs`;
const names = (dirs) => [...dirs].map((d) => crates.find((c) => c.dir === d)?.name ?? d).sort();

function planOf(changed, context = {}) {
  const result = mod.plan(changed, { crates, ...context });
  return { ...result, reached: names(result.why.keys()), everything: result.everything.length > 0 };
}

// 1. The crates a change reaches: the touched crates and every crate that depends on them.

test("a change to a crate's code reaches it and every crate that depends on it, at any depth, and no other", () => {
  const r = planOf([`${C}crates/construct-params/src/lib.rs`]);
  assert.equal(r.everything, false);
  assert.deepEqual(r.reached, [
    'construct-api',
    'construct-cli',
    'construct-params',
    'construct-regen',
    'construct-shapes',
    'construct-shapes-kernel',
    'construct-slabs',
    'construct-styles',
    'construct-walls',
    'spare-server',
  ]);
  assert.deepEqual(r.steps, {
    construct: ['construct-api', 'construct-cli', 'construct-params', 'construct-regen', 'construct-shapes', 'construct-slabs', 'construct-styles', 'construct-walls'],
    transport: [],
    server: ['spare-server'],
    services: [],
    store: [],
    'shapes-kernel': ['construct-shapes-kernel'],
    solidcore: [],
  });
});

test('a leaf crate reaches itself alone', () => {
  const r = planOf([`${C}crates/construct-cli/src/main.rs`, `${C}crates/construct-cli/tests/cli.rs`]);
  assert.deepEqual(r.reached, ['construct-cli']);
  assert.deepEqual(r.steps.construct, ['construct-cli']);
  for (const step of ['transport', 'server', 'services', 'store', 'shapes-kernel', 'solidcore']) assert.deepEqual(r.steps[step], [], step);
});

test("a change to a crate's test, data or manifest reaches the crate and the crates that depend on it", () => {
  for (const file of ['tests/walls.rs', 'tests/cases/one.json', 'Cargo.toml', 'README.md', 'clippy.toml']) {
    const r = planOf([`${C}crates/construct-walls/${file}`]);
    assert.deepEqual(r.reached, ['construct-api', 'construct-cli', 'construct-regen', 'construct-shapes', 'construct-shapes-kernel', 'construct-walls', 'spare-server'], file);
  }
});

test('the kit reaches its services, the store and the server; the store reaches the server', () => {
  const kit = planOf([`${KIT}src/id.rs`]);
  assert.deepEqual(kit.steps.services, ['kit-accounts', 'kit-store-tikv']);
  assert.deepEqual(kit.steps.store, ['kit-store-tikv']);
  assert.deepEqual(kit.steps.server, ['spare-server']);
  assert.deepEqual(kit.steps.transport, ['construct-transport']);
  const store = planOf(['projects/kit/services/store/src/lib.rs']);
  assert.deepEqual(store.reached, ['kit-store-tikv', 'spare-server']);
});

test('solidcore reaches the server, the kernel package and its own check', () => {
  const r = planOf([`${SOLIDCORE}src/seam_cut.rs`]);
  assert.deepEqual(r.reached, ['construct-shapes-kernel', 'geom-solidcore', 'spare-server']);
  assert.deepEqual(r.steps.solidcore, ['geom-solidcore']);
});

// 2. A dev-dependency: the tests that use a reached crate run, and reach no further.

test('a crate whose tests use a reached crate runs its tests; the crates that depend on it are not reached through it', () => {
  const r = planOf([`${C}crates/construct-slabs/src/lib.rs`]);
  assert.deepEqual(r.reached, ['construct-slabs', 'construct-walls']);
  assert.deepEqual(r.why.get(at('construct-walls')), ['its tests use construct-slabs']);
  const shapes = planOf([`${C}crates/construct-shapes/src/lib.rs`]);
  assert.deepEqual(shapes.reached, ['construct-shapes', 'construct-shapes-kernel']);
});

// 3. Why each crate was chosen.

test('the plan says why each crate was chosen', () => {
  const r = planOf([`${C}crates/construct-params/src/lib.rs`]);
  assert.deepEqual(r.why.get(at('construct-params')), [`${C}crates/construct-params/src/lib.rs changed`]);
  assert.deepEqual(r.why.get(`${C}server/`), ['it depends on construct-api']);
  assert.deepEqual(r.why.get(at('construct-regen')), ['it depends on construct-walls']);
  const words = mod.describe(mod.plan([`${C}crates/construct-params/src/lib.rs`], { crates }), crates).join('\n');
  assert.match(words, /10 crates reached/);
  assert.match(words, /spare-server: it depends on construct-api/);
  assert.match(words, /transport: \(not run\)/);
});

// 4. What every crate is built with, and unknown code, run every step whole.

test('what every crate is built with runs every step on all its crates', () => {
  // Outside the workflow's paths, so only being what every crate is built with runs everything.
  const inWorkflow = () => false;
  for (const file of [
    'Cargo.toml',
    'Cargo.lock',
    `${C}server/Cargo.lock`,
    `${C}server/Cargo.toml`,
    'projects/kit/services/Cargo.lock',
    `${C}server/shapes-kernel/Cargo.lock`,
    `${SOLIDCORE}Cargo.lock`,
    'rust-toolchain.toml',
    `${C}server/shapes-kernel/.cargo/config.toml`,
    '.github/workflows/construct-server.yml',
    `${B}rust_targets.mjs`,
    `${B}select.mjs`,
    `${B}package.json`,
    `${B}package-lock.json`,
    `${C}server/build.rs`,
    `${C}crates/construct-styles/build.rs`,
  ]) {
    const r = planOf([file], { inWorkflow });
    assert.equal(r.everything, true, file);
    assert.deepEqual(r.steps.construct.length, crates.filter((c) => c.dir.startsWith(`${C}crates/`)).length, file);
    assert.deepEqual(r.steps.server, ['spare-server'], file);
    assert.deepEqual(r.steps.store, ['kit-store-tikv'], file);
    assert.deepEqual(r.steps.services, ['kit-accounts', 'kit-store-tikv'], file);
    assert.deepEqual(r.steps.transport, ['construct-transport'], file);
    assert.deepEqual(r.steps['shapes-kernel'], ['construct-shapes-kernel'], file);
    assert.deepEqual(r.steps.solidcore, ['geom-solidcore'], file);
  }
});

test('a clippy, rustfmt or toolchain setting reaches every crate under its folder, not only the one holding it', () => {
  const server = planOf([`${C}server/clippy.toml`]);
  assert.equal(server.everything, false);
  assert.deepEqual(server.reached, ['construct-shapes-kernel', 'spare-server']);
  const underC = crates.filter((c) => c.dir.startsWith(C)).map((c) => c.name).sort();
  for (const file of [`${C}clippy.toml`, `${C}.clippy.toml`, `${C}rustfmt.toml`, `${C}.rustfmt.toml`, `${C}rust-toolchain.toml`, `${C}rust-toolchain`]) {
    const r = planOf([file], { inWorkflow: () => true });
    assert.equal(r.everything, false, file);
    assert.deepEqual(r.reached, underC, file);
    assert.deepEqual(r.why.get(`${C}server/`), [`it is under ${file}`], file);
  }
  assert.deepEqual(planOf([`${C}crates/construct-slabs/rustfmt.toml`]).reached, ['construct-slabs', 'construct-walls']);
});

test('a path the plan cannot place runs every step; a name with a quote or a letter outside ASCII is placed', () => {
  for (const file of [`${C}crates/construct-cli/src/caf\ufffd.rs`, `${C}crates/construct-cli/src/a\tb.rs`, '/abs/x.rs', `${C}crates/construct-cli/../x.rs`, `${C}crates/construct-cli/./src/x.rs`, `${C}crates//x.rs`, '']) {
    const r = planOf([file], { inWorkflow: () => false });
    assert.equal(r.everything, true, JSON.stringify(file));
    assert.match(mod.plan([file], { crates }).everything[0], /a path the plan cannot place/);
  }
  for (const file of [`${C}crates/construct-cli/src/caf\u00e9.rs`, `${C}crates/construct-cli/tests/say "hi".rs`]) {
    const r = planOf([file]);
    assert.equal(r.everything, false, file);
    assert.deepEqual(r.reached, ['construct-cli'], file);
  }
});

test('a module named build.rs is not a build script: it reaches its crate', () => {
  const r = planOf([`${C}crates/construct-walls/src/build.rs`]);
  assert.equal(r.everything, false);
  assert.ok(r.reached.includes('construct-walls'));
});

test("a file in the workflow's paths that no crate claims runs every step; one outside them runs none", () => {
  const inWorkflow = realWorkflowPaths();
  assert.equal(inWorkflow(`${C}design-notes.txt`), false);
  assert.equal(planOf([`${C}library/unclaimed.json`], { inWorkflow }).everything, true);
  assert.equal(planOf(['design/ribbon/icons.svg'], { inWorkflow }).everything, true);
  const outside = planOf(['projects/spare-office/web/index.html'], { inWorkflow });
  assert.equal(outside.everything, false);
  assert.deepEqual(outside.reached, []);
});

// 5. Words and the browser test's own files reach no crate.

test("words, the notes and the browser test's own files reach no crate", () => {
  const inWorkflow = () => true;
  for (const file of [`${C}README.md`, 'README.md', `${C}notes/CON-A1.md`, `${C}notes/A13-bench/results.csv`, `${B}two_browsers.mjs`, `${B}states.mjs`, `${B}check_skipped_words.mjs`, `${B}rust_targets.test.mjs`]) {
    const r = planOf([file], { inWorkflow });
    assert.equal(r.everything, false, file);
    assert.deepEqual(r.reached, [], file);
  }
});

test("a change to another workflow whose caches the caches test reads reaches no crate, and one to this workflow's own file runs every step", () => {
  const inWorkflow = realWorkflowPaths();
  const text = fs.readFileSync(path.join(root, '.github/workflows/construct-server.yml'), 'utf8');
  const self = '.github/workflows/construct-server.yml';
  const others = YAML.parse(text).on.pull_request.paths.filter((p) => p.startsWith('.github/workflows/') && p !== self);
  assert.ok(others.length >= 11, 'the workflow runs on a change to each workflow whose caches it holds');
  for (const file of others) {
    assert.equal(inWorkflow(file), true, `${file} is in the workflow's paths`);
    const r = planOf([file], { inWorkflow });
    assert.equal(r.everything, false, file);
    assert.deepEqual(r.reached, [], file);
  }
  assert.equal(planOf([self], { inWorkflow }).everything, true);
});

test('a Rust file in the browser test folder is Rust: it reaches the server', () => {
  const r = planOf([`${B}fixtures/helper.rs`], { inWorkflow: () => true });
  assert.equal(r.everything, false);
  assert.deepEqual(r.reached, ['spare-server']);
});

test('the browser test file that holds the kernel package to the native build reaches that package alone', () => {
  const reads = mod.readsOf(crates, () => '{"programs": []}', mod.READS.filter((row) => row.crate === 'construct-shapes-kernel'));
  const r = planOf([`${B}same_bytes.mjs`], { reads });
  assert.deepEqual(r.reached, ['construct-shapes-kernel']);
});

// 6. What crates compile in, and what they read as they run.

test('a file a crate compiles in reaches it, from its sources and its tests', () => {
  const files = {
    [`${C}crates/construct-doorgen/src/template.rs`]: 'const T: &str = include_str!(\n    "../../../library/doors-windows/fixed-window.json"\n);',
    [`${C}crates/construct-styles/tests/fills.rs`]: 'const F: &[u8] = include_bytes!("../../../library/fills/brick.pat");',
    [`${C}crates/construct-regen/src/gen.rs`]: 'include!("../../../library/generated.rs");',
    [`${C}server/src/http.rs`]: 'static CORE: Dir = include_dir!("$CARGO_MANIFEST_DIR/../app/core");',
    [`${C}server/tests/kernel.rs`]: '#[path = "../../crates/construct-regen/tests/kernel_suite/mod.rs"]\nmod suite;',
  };
  const list = (dir) => Object.keys(files).filter((f) => f.startsWith(dir));
  const compiled = mod.compiledIn(crates, list, (f) => files[f]);
  assert.deepEqual(compiled.files[`${C}library/doors-windows/fixed-window.json`], [at('construct-doorgen')]);
  assert.deepEqual(compiled.files[`${C}library/fills/brick.pat`], [at('construct-styles')]);
  assert.deepEqual(compiled.files[`${C}library/generated.rs`], [at('construct-regen')]);
  assert.deepEqual(compiled.folders, [
    { at: `${C}app/core/`, dir: `${C}server/` },
    { at: `${C}crates/construct-regen/tests/kernel_suite/`, dir: `${C}server/` },
  ]);
  const cases = [
    [`${C}library/doors-windows/fixed-window.json`, ['construct-doorgen']],
    [`${C}library/fills/brick.pat`, ['construct-api', 'construct-cli', 'construct-regen', 'construct-shapes', 'construct-shapes-kernel', 'construct-styles', 'spare-server']],
    [`${C}app/core/frame.js`, ['spare-server']],
    [`${C}crates/construct-regen/tests/kernel_suite/walls.rs`, ['construct-api', 'construct-cli', 'construct-regen', 'construct-shapes', 'construct-shapes-kernel', 'spare-server']],
  ];
  for (const [file, want] of cases) assert.deepEqual(planOf([file], { compiled }).reached, want, file);
});

test("a #[path]'s folder, its modules and what they compile in reach the crate that names the #[path]", () => {
  const files = {
    [`${C}crates/construct-doorgen/tests/shared.rs`]: '#[path = "../../construct-regen/tests/common/cases.rs"]\nmod cases;',
    [`${C}crates/construct-regen/tests/common/cases.rs`]: 'mod more;\nconst K: &str = include_str!("../../../../library/kernel/k.json");',
    [`${C}crates/construct-regen/tests/common/cases/more.rs`]: '#[path = "../../../../construct-styles/tests/deep/x.rs"]\nmod x;',
    [`${C}crates/construct-styles/tests/deep/x.rs`]: 'include!("../../../../library/kernel/gen.rs");',
  };
  const list = (dir) => Object.keys(files).filter((f) => f.startsWith(dir));
  const compiled = mod.compiledIn(crates, list, (f) => files[f]);
  for (const file of [
    `${C}crates/construct-regen/tests/common/cases.rs`,
    `${C}crates/construct-regen/tests/common/cases/more.rs`,
    `${C}crates/construct-regen/tests/common/other.rs`,
    `${C}library/kernel/k.json`,
    `${C}crates/construct-styles/tests/deep/y.rs`,
    `${C}library/kernel/gen.rs`,
  ]) {
    const r = planOf([file], { compiled });
    assert.ok(r.reached.includes('construct-doorgen'), `${file} reaches construct-doorgen`);
    assert.deepEqual(r.why.get(at('construct-doorgen')), [`it compiles in or reads ${file}`], file);
  }
  assert.deepEqual(planOf([`${C}crates/construct-regen/tests/other/x.rs`], { compiled }).reached.includes('construct-doorgen'), false);
});

// 7. A crate of a step that switches on a feature the chosen crates' build leaves off joins them.

// The made-up crates with their edges (every dependency, asking for no feature) and features.
const withEdges = (change) => {
  const graph = crates.map((c) => ({
    ...c,
    deps: [...c.deps],
    devDeps: [...c.devDeps],
    edges: c.deps.map((dir) => ({ dir, name: crates.find((d) => d.dir === dir).name, kind: 'normal', features: [], defaults: true, optional: false })),
    features: {},
  }));
  change(new Map(graph.map((c) => [c.name, c])));
  return graph;
};
const edge = (name, more = {}) => ({ dir: at(name), name, kind: 'normal', features: [], defaults: true, optional: false, ...more });
const SHAPES = `${C}crates/construct-shapes/src/lib.rs`;
const joinersOf = (graph, chosen, options) =>
  names(mod.featureJoiners(chosen.map(at), graph.filter(mod.STEPS.construct), graph, options).keys());

test("a crate that switches on a feature the chosen crates' build leaves off joins them, until none is left", () => {
  // construct-regen's feature `server`, which construct-api switches on; construct-shapes builds with
  // regen and leaves it off. The crates job builds every crate with all its features (ALL_FEATURES),
  // so regen, which the build compiles, joins for its own.
  const graph = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').features = ['server'];
  });
  const r = mod.plan([SHAPES], { crates: graph });
  assert.deepEqual(r.steps.construct, ['construct-api', 'construct-regen', 'construct-shapes']);
  assert.deepEqual(r.why.get(at('construct-api')), ["it switches on the feature server of construct-regen, which the chosen crates' build leaves off"]);
  assert.deepEqual(r.why.get(at('construct-regen')), ["it switches on its own feature server, which the chosen crates' build leaves off"]);
  assert.deepEqual(r.steps.server, []);
  // In a step not built with all features, regen does not join for its own; construct-cli, which
  // builds with construct-api, a crate of the step, does not join through it.
  assert.deepEqual(joinersOf(graph, ['construct-shapes']), ['construct-api']);
  assert.deepEqual(joinersOf(graph, ['construct-shapes'], { allFeatures: true }), ['construct-api', 'construct-regen']);
  // When the change reaches construct-api already, nothing joins.
  assert.deepEqual(mod.plan([`${C}crates/construct-regen/src/lib.rs`], { crates: graph }).why.get(at('construct-api')), ['it depends on construct-regen']);
  // A feature switched on from a [features] table, in a crate the build compiles only once another
  // crate joined: construct-api, joined, builds with construct-transport, whose `y` construct-doorgen
  // switches on.
  const chain = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').features = ['server'];
    g.get('construct-api').deps.push(at('construct-transport'));
    g.get('construct-api').edges.push(edge('construct-transport', { name: 'transport' }));
    g.get('construct-transport').features = { y: [] };
    g.get('construct-doorgen').edges.push(edge('construct-transport', { name: 'transport', kind: 'dev' }));
    g.get('construct-doorgen').features = { all: ['transport?/y'] };
  });
  const c = mod.plan([SHAPES], { crates: chain });
  assert.deepEqual(c.steps.construct, ['construct-api', 'construct-doorgen', 'construct-regen', 'construct-shapes', 'construct-transport']);
  assert.deepEqual(c.why.get(at('construct-doorgen')), ["it switches on the feature y of construct-transport, which the chosen crates' build leaves off"]);
  // featureJoiners itself goes round until none is left, each round against the build so far.
  assert.deepEqual(joinersOf(chain, ['construct-shapes']), ['construct-api', 'construct-doorgen']);
  // Default features: construct-shapes asks regen for none, construct-cli for its defaults.
  const defaults = withEdges((g) => {
    g.get('construct-regen').features = { default: ['fast'], fast: [] };
    g.get('construct-shapes').edges.find((e) => e.name === 'construct-regen').defaults = false;
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').defaults = false;
    g.get('construct-cli').edges.push(edge('construct-regen'));
  });
  const d = mod.plan([SHAPES], { crates: defaults });
  assert.deepEqual(d.steps.construct, ['construct-cli', 'construct-regen', 'construct-shapes']);
  assert.deepEqual(d.why.get(at('construct-cli')), ["it switches on the default features of construct-regen, which the chosen crates' build leaves off"]);
  assert.deepEqual(d.why.get(at('construct-regen')), ["it switches on its own default features, its own feature fast, which the chosen crates' build leaves off"]);
  assert.deepEqual(joinersOf(defaults, ['construct-shapes']), ['construct-cli']);
  // Asked for by construct-shapes itself, the defaults are on, and `fast` with them: no one joins for
  // them; nor for the default features of a crate that has none.
  const asked = withEdges((g) => {
    g.get('construct-regen').features = { default: ['fast'], fast: [] };
    g.get('construct-cli').edges.push(edge('construct-regen', { features: ['fast'] }));
  });
  assert.deepEqual(joinersOf(asked, ['construct-shapes']), []);
  const none = withEdges((g) => {
    g.get('construct-shapes').edges.find((e) => e.name === 'construct-regen').defaults = false;
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').defaults = false;
    g.get('construct-cli').edges.push(edge('construct-regen'));
  });
  assert.deepEqual(joinersOf(none, ['construct-shapes']), []);
  // A crate's dev-dependency on itself: its tests switch the feature on in the build of every crate
  // of the step, so regen, which construct-shapes' build compiles, joins.
  const self = withEdges((g) => {
    g.get('construct-regen').features = { t: [] };
    g.get('construct-regen').edges.push(edge('construct-regen', { kind: 'dev', features: ['t'] }));
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: self }).steps.construct, ['construct-regen', 'construct-shapes']);
  assert.deepEqual(joinersOf(self, ['construct-shapes']), ['construct-regen']);
  assert.deepEqual(mod.featureJoiners([at('construct-shapes')], self.filter(mod.STEPS.construct), self), new Map([[at('construct-regen'), "it switches on its own feature t, which the chosen crates' build leaves off"]]));
});

test('what a crate brings in from outside its step switches features on too; what the build may leave off does not hold a crate back', () => {
  // construct-doorgen builds with kit-store-tikv, outside the step, which asks kit-core for `x`.
  const through = withEdges((g) => {
    g.get('kit-core').features = { x: [] };
    g.get('kit-store-tikv').edges[0].features = ['x'];
    g.get('construct-doorgen').deps.push('projects/kit/services/store/');
    g.get('construct-doorgen').edges.push(edge('projects/kit/services/store/', { name: 'kit-store-tikv' }));
  });
  const t = mod.plan([SHAPES], { crates: through });
  assert.deepEqual(t.steps.construct, ['construct-doorgen', 'construct-shapes']);
  assert.deepEqual(t.why.get(at('construct-doorgen')), ["it switches on the feature x of kit-core (through kit-store-tikv), which the chosen crates' build leaves off"]);
  // Through a crate outside the step to one inside it (kit-accounts' construct-api), that crate answers
  // for what it switches on: construct-api joins, not construct-doorgen.
  const answers = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').features = ['server'];
    g.get('kit-accounts').deps.push(at('construct-api'));
    g.get('construct-doorgen').deps.push('projects/kit/services/accounts/');
  });
  assert.deepEqual(joinersOf(answers, ['construct-shapes']), ['construct-api']);
  // An optional dependency of a crate the build compiles (construct-walls asks construct-styles for
  // `z`) may not be built with it: construct-doorgen, which asks for `z`, joins, and so does
  // construct-walls, whose ask holds once a feature of its own builds that dependency.
  const optional = withEdges((g) => {
    g.get('construct-styles').features = { z: [] };
    g.get('construct-walls').edges.push(edge('construct-styles', { features: ['z'], optional: true }));
    g.get('construct-doorgen').deps.push(at('construct-styles'));
    g.get('construct-doorgen').edges.push(edge('construct-styles', { features: ['z'] }));
  });
  assert.deepEqual(joinersOf(optional, ['construct-shapes']), ['construct-doorgen', 'construct-walls']);
  assert.deepEqual(mod.plan([SHAPES], { crates: optional }).steps.construct, ['construct-doorgen', 'construct-shapes', 'construct-styles', 'construct-walls']);
  // A crate the build reaches only through an optional dependency (construct-walls'
  // construct-transport) may not be built: what it asks for (construct-styles' `z`) is not on, and it
  // joins for it.
  const optional2 = withEdges((g) => {
    g.get('construct-styles').features = { z: [] };
    g.get('construct-walls').deps.push(at('construct-transport'));
    g.get('construct-walls').edges.push(edge('construct-transport', { optional: true }));
    g.get('construct-transport').edges.push(edge('construct-styles', { features: ['z'] }));
  });
  assert.deepEqual(joinersOf(optional2, ['construct-shapes']), ['construct-transport']);
  // The tests of a crate the build compiles but does not choose are not built: construct-walls' ask
  // of `z` in its dev-dependency is not on, and construct-walls joins for it.
  const dev = withEdges((g) => {
    g.get('construct-styles').features = { z: [] };
    g.get('construct-walls').edges.push(edge('construct-styles', { kind: 'dev', features: ['z'] }));
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: dev }).steps.construct, ['construct-shapes', 'construct-styles', 'construct-walls']);
  // A chosen crate's tests are built: construct-walls' dev-dependency construct-slabs is compiled, and
  // construct-doorgen, which asks it for `q`, joins; once construct-walls' tests ask for `q` too, no one.
  const tests = (q) =>
    withEdges((g) => {
      g.get('construct-slabs').features = { q: [] };
      g.get('construct-walls').edges.push(edge('construct-slabs', { kind: 'dev', features: q }));
      g.get('construct-doorgen').edges.push(edge('construct-slabs', { features: ['q'] }));
    });
  const WALLS = `${C}crates/construct-walls/src/lib.rs`;
  assert.deepEqual(mod.plan([WALLS], { crates: tests([]) }).steps.construct, [
    'construct-api',
    'construct-cli',
    'construct-doorgen',
    'construct-regen',
    'construct-shapes',
    'construct-slabs',
    'construct-walls',
  ]);
  assert.deepEqual(mod.plan([WALLS], { crates: tests(['q']) }).steps.construct, ['construct-api', 'construct-cli', 'construct-regen', 'construct-shapes', 'construct-walls']);
  // A feature of a crate the build does not compile brings no one.
  const unbuilt = withEdges((g) => {
    g.get('construct-transport').features = { y: [] };
    g.get('construct-doorgen').edges.push(edge('construct-transport', { features: ['y'] }));
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: unbuilt }).steps.construct, ['construct-shapes']);
  // A chosen crate is built with all its features: construct-doorgen's ask of construct-shapes' `s`
  // is on.
  const chosenAll = withEdges((g) => {
    g.get('construct-shapes').features = { s: [] };
    g.get('construct-doorgen').edges.push(edge('construct-shapes', { features: ['s'] }));
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: chosenAll }).steps.construct, ['construct-shapes']);
  assert.deepEqual(joinersOf(chosenAll, ['construct-shapes']), ['construct-doorgen']);
  // Not optional, it is built, and `z` is on.
  const sure = withEdges((g) => {
    g.get('construct-styles').features = { z: [] };
    g.get('construct-walls').edges.push(edge('construct-styles', { features: ['z'] }));
    g.get('construct-doorgen').edges.push(edge('construct-styles', { features: ['z'] }));
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: sure }).steps.construct, ['construct-shapes']);
  // A feature a chosen crate's default features switch on in a dependency ("dep/feature") is on.
  const table = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    g.get('construct-api').edges.find((e) => e.name === 'construct-regen').features = ['server'];
    g.get('construct-shapes').features = { default: ['construct-regen/server'] };
  });
  assert.deepEqual(mod.plan([SHAPES], { crates: table }).steps.construct, ['construct-shapes']);
  // A chosen crate built with all its features builds its optional dependencies too: construct-api's
  // optional `server` of regen is on, and construct-doorgen, which asks for it as well, stays out.
  const all = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    Object.assign(g.get('construct-api').edges.find((e) => e.name === 'construct-regen'), { features: ['server'], optional: true });
    g.get('construct-doorgen').edges.push(edge('construct-regen', { features: ['server'] }));
  });
  const a = mod.plan([`${C}crates/construct-api/src/lib.rs`], { crates: all });
  assert.deepEqual(a.steps.construct, ['construct-api', 'construct-cli']);
  assert.deepEqual(joinersOf(all, ['construct-api', 'construct-cli']), ['construct-doorgen']);
  // What the build surely switches on, read the same way.
  const on = mod.featuresOn(new Set([at('construct-shapes')]), new Map(table.map((g) => [g.dir, g])));
  assert.deepEqual([...on.get(at('construct-regen'))].sort(), ['default', 'server']);
});

test("a crate that joins a later step and is a crate of an earlier one grows that step's build: the steps are gone round again", () => {
  // Made-up steps: `early` holds construct-transport too, and none of the change's crates. A change to
  // construct-cli: construct-transport joins `late` (it switches on regen's `server`, which
  // construct-cli's build leaves off); chosen in `early` then, its build compiles kit-accounts, whose
  // `a` construct-doorgen switches on, so construct-doorgen joins `early` in the second round.
  const graph = withEdges((g) => {
    g.get('construct-regen').features = { server: [] };
    g.get('construct-transport').edges.push(edge('construct-regen', { features: ['server'] }));
    g.get('construct-transport').deps.push('projects/kit/services/accounts/');
    g.get('kit-accounts').features = { a: [] };
    g.get('construct-doorgen').edges.push(edge('projects/kit/services/accounts/', { name: 'kit-accounts', features: ['a'] }));
  });
  const steps = {
    early: (c) => ['construct-doorgen', 'construct-styles', 'construct-transport'].includes(c.name),
    late: (c) => ['construct-cli', 'construct-transport'].includes(c.name),
  };
  const r = mod.plan([`${C}crates/construct-cli/src/main.rs`], { crates: graph, steps });
  assert.deepEqual(r.steps, { early: ['construct-doorgen', 'construct-transport'], late: ['construct-cli', 'construct-transport'] });
  assert.deepEqual(r.why.get(at('construct-doorgen')), ["it switches on the feature a of kit-accounts, which the chosen crates' build leaves off"]);
});

test('what Rust code reads as it runs reaches the crate that reads it', () => {
  const register = JSON.stringify({
    programs: [
      { program: 'spare-construct', pinned_by: { file: `${C}server/shapes-kernel/tests/package.rs`, test: 't' } },
      { program: 'spare-office', pinned_by: { file: 'projects/spare-office/x.rs', test: 't' } },
    ],
  });
  const reads = mod.readsOf(crates, () => register, [
    { by: `${C}crates/construct-transport/tests/support/mod.rs`, reads: ['tools/transport-truth/'] },
    { by: `${C}server/tests/kernel.rs`, reads: [], register: 'interim.json' },
    { crate: 'kit-store-tikv', reads: [`${C}server/scripts/`] },
  ]);
  assert.deepEqual(planOf(['tools/transport-truth/projects/a.json'], { reads }).reached, ['construct-transport']);
  assert.deepEqual(planOf(['interim.json'], { reads }).reached, ['spare-server']);
  assert.deepEqual(planOf([`${C}server/shapes-kernel/tests/package.rs`], { reads }).reached, ['construct-shapes-kernel', 'spare-server']);
  assert.deepEqual(reads.filter((r) => r.by === `${C}server/tests/kernel.rs`).map((r) => r.at), ['interim.json', `${C}server/shapes-kernel/tests/package.rs`], "only the Construct rows' files");
  const scripts = planOf([`${C}server/scripts/run-checklist.sh`], { reads });
  assert.deepEqual(scripts.reached, ['kit-store-tikv', 'spare-server']);
  assert.deepEqual(scripts.steps.store, ['kit-store-tikv']);
  assert.throws(() => mod.readsOf(crates, () => register, [{ crate: 'no-such-crate', reads: ['x'] }]), /no-such-crate/);
});

test('a path named outside its crate is found in a Rust source, but not in what compiledIn follows or in a comment', () => {
  assert.deepEqual(mod.outsideNames('let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/x");'), [
    'let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/x");',
  ]);
  assert.equal(mod.outsideNames('let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");').length, 1);
  assert.equal(mod.outsideNames('fn c() -> PathBuf { here.join("..") }').length, 1);
  assert.equal(mod.outsideNames('let up = Path::new(env!("CARGO_MANIFEST_DIR")).parent();').length, 1);
  assert.deepEqual(
    mod.outsideNames(
      [
        'const A: &str = include_str!("../../x.json");',
        'const B: &[u8] = include_bytes!(\n    "../y.bin"\n);',
        'static D: Dir = include_dir!("$CARGO_MANIFEST_DIR/../app/core");',
        '#[path = "../../z/mod.rs"]',
        'include!("../gen.rs");',
        '// a comment about "../x"',
        'let range = 0..10; let s = "...";',
      ].join('\n'),
    ),
    [],
  );
  // Places whose paths the plan cannot follow: the working folder, a path's pop(), a path from the
  // environment; not cargo's own variables, a value from the environment, a list's pop(), or a
  // command's working folder.
  assert.deepEqual(mod.outsideNames('let here = std::env::current_dir().unwrap();'), ['current_dir()']);
  assert.deepEqual(mod.outsideNames('let mut path = PathBuf::from(x);\npath.pop();'), ["a path's pop() (path)"]);
  assert.deepEqual(mod.outsideNames('fn up(p: &mut PathBuf) { p.pop(); }'), ["a path's pop() (p)"]);
  assert.deepEqual(mod.outsideNames('let dir = std::env::var_os(FOLDER).unwrap();'), ['a path from the environment (FOLDER)']);
  assert.deepEqual(mod.outsideNames('let data = PathBuf::from(env::var("DATA").unwrap());'), ['a path from the environment (DATA)']);
  assert.deepEqual(
    mod.outsideNames(
      [
        'let pd = std::env::var("STACK_PD").unwrap();',
        'let out = PathBuf::from(env!("OUT_DIR")).join("x");',
        'let tmp = Path::new(env!("CARGO_TARGET_TMPDIR")).join("y");',
        'let last = edits.pop();',
        'cmd.current_dir(&dir);',
        '    // let here = std::env::current_dir()?;',
      ].join('\n'),
    ),
    [],
  );
});

// What a source reads outside its crate must be under a row of READS for that source, path by path.
test('every path outside its crate a Rust source reads must be under a row of READS for that source', () => {
  const swap = `${C}server/tests/swap.rs`;
  const dir = `${C}server/`;
  const there = new Map([
    [`${C}app`, 'folder'],
    [`${C}app/core/frame.js`, 'file'],
    [`${C}crates/construct-api/src/cloud`, 'folder'],
    [`${C}library/doors`, 'folder'],
    ['tools', 'folder'],
    ['tools/transport-truth', 'folder'],
    ['README.md', 'file'],
  ]);
  const exists = (p) => there.get(p);
  const text = 'let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");\nlet a = Path::new(root).join("app/core/frame.js");\n';
  const rows = [{ by: swap, reads: [`${C}app/`] }];
  assert.deepEqual(mod.unreadOutside(swap, dir, text, rows, exists), []);
  // A path a comment names is not read.
  assert.deepEqual(mod.unreadOutside(swap, dir, `${text}  // as "crates/construct-api/src/cloud" does\n`, rows, exists), []);
  // The same source reads one more place below its root.
  const more = `${text}let b = Path::new(root).join("crates/construct-api/src/cloud");\n`;
  assert.deepEqual(mod.unreadOutside(swap, dir, more, rows, exists), [`${C}crates/construct-api/src/cloud`]);
  assert.deepEqual(mod.unreadOutside(swap, dir, more, [{ by: swap, reads: [`${C}app/`, `${C}crates/construct-api/src/cloud/`] }], exists), []);
  // Below a higher root too, a bare folder name as well; a name nothing in the repository answers to
  // is not a read, nor a bare file name (not checked: it names files in many folders).
  const higher = `${text}let up = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."); let r = Path::new(up).join("tools"); let m = "README.md"; let n = "nothing/here";\n`;
  assert.deepEqual(mod.unreadOutside(swap, dir, higher, rows, exists), ['tools']);
  // A step straight to a place no row covers.
  const truth = `${text}let t = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/transport-truth");\n`;
  assert.deepEqual(mod.unreadOutside(swap, dir, truth, rows, exists), ['tools/transport-truth']);
  // A row for another source covers nothing here.
  const other = [{ by: `${C}server/tests/hosting.rs`, reads: [`${C}library/`] }];
  assert.deepEqual(mod.unreadOutside(swap, dir, 'let t = here.join("../library/doors");', other, exists), [`${C}library/doors`]);
  // A step up from the crate's folder by parent(): every folder above it is a root.
  assert.deepEqual(mod.unreadOutside(swap, dir, 'let up = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("library/doors");', rows, exists), [`${C}library/doors`]);
  // A mark needs some row for the source.
  assert.deepEqual(mod.unreadOutside(`${C}server/tests/x.rs`, dir, 'let here = std::env::current_dir()?;', rows, exists), ['current_dir()']);
  assert.deepEqual(mod.unreadOutside(swap, dir, 'let here = std::env::current_dir()?;', rows, exists), []);
  // Inside its own crate, and above the repository, are no reads outside it.
  assert.deepEqual(mod.unreadOutside(swap, dir, 'let a = here.join("../server/src"); let b = r#"<a href="../../../../../x">"#;', rows, exists), []);
});

// 8. Crate metadata: dev-dependencies, build scripts, edges and features, with `dev`.

test('cargo metadata gives each crate its dev-dependencies and build script, with dev', async () => {
  const { cratesFromMetadata } = await import('./select.mjs');
  const meta = {
    workspace_root: '/r',
    packages: [
      {
        name: 'construct-styles',
        manifest_path: '/r/projects/spare-construct/crates/construct-styles/Cargo.toml',
        targets: [
          { kind: ['lib'], src_path: '/r/projects/spare-construct/crates/construct-styles/src/lib.rs' },
          { kind: ['custom-build'], src_path: '/r/projects/spare-construct/crates/construct-styles/build.rs' },
        ],
        dependencies: [
          {
            name: 'construct-params',
            rename: 'params',
            path: '/r/projects/spare-construct/crates/construct-params',
            kind: null,
            features: ['server'],
            uses_default_features: false,
            optional: true,
          },
          { name: 'construct-gen', path: '/r/projects/spare-construct/crates/construct-gen', kind: 'build', features: [], uses_default_features: true },
          { name: 'construct-walls', path: '/r/projects/spare-construct/crates/construct-walls', kind: 'dev', features: ['memory'], uses_default_features: true },
          { name: 'serde', kind: 'dev', features: ['derive'], uses_default_features: true },
        ],
        features: { default: ['fast'], fast: [], cloud: ['params/cloud'] },
      },
    ],
  };
  assert.deepEqual(cratesFromMetadata([JSON.stringify(meta)], { dev: true }), [
    {
      name: 'construct-styles',
      dir: `${C}crates/construct-styles/`,
      deps: [`${C}crates/construct-params/`, `${C}crates/construct-gen/`],
      devDeps: [`${C}crates/construct-walls/`],
      buildScript: `${C}crates/construct-styles/build.rs`,
      edges: [
        { dir: `${C}crates/construct-params/`, name: 'params', kind: 'normal', features: ['server'], defaults: false, optional: true },
        { dir: `${C}crates/construct-gen/`, name: 'construct-gen', kind: 'build', features: [], defaults: true, optional: false },
        { dir: `${C}crates/construct-walls/`, name: 'construct-walls', kind: 'dev', features: ['memory'], defaults: true, optional: false },
      ],
      features: { default: ['fast'], fast: [], cloud: ['params/cloud'] },
    },
  ]);
  assert.deepEqual(Object.keys(cratesFromMetadata([JSON.stringify(meta)])[0]), ['name', 'dir', 'deps']);
});

// 9. The real repository: its crates, its sources and the workflow.

let real;
const realContext = () => {
  if (real) return real;
  let file = process.env.RUST_TARGETS_METADATA;
  if (!file) {
    file = path.join(os.tmpdir(), `rust-targets-metadata-${process.pid}.jsonl`);
    writeMetadata(file);
  }
  const lines = fs.readFileSync(file, 'utf8').split('\n');
  real = { file, context: mod.context(lines), metas: lines.filter((l) => l.trim()).map((l) => JSON.parse(l)) };
  return real;
};
function realWorkflowPaths() {
  return realContext().context.inWorkflow;
}
const realPlan = (changed) => {
  const { context } = realContext();
  const result = mod.plan(changed, context);
  const byDir = new Map(context.crates.map((c) => [c.dir, c.name]));
  return { ...result, reached: [...result.why.keys()].map((d) => byDir.get(d)).sort() };
};
// The repository's tracked files, and the first one a pattern matches: the tests below choose their
// example files this way, so a file moved or renamed does not fail them.
let tracked;
const trackedFiles = () => {
  if (!tracked) {
    const r = spawnSync('git', ['ls-files', '-z'], { cwd: root, maxBuffer: 1 << 28 });
    assert.equal(r.status, 0, `git ls-files: ${r.stderr}`);
    tracked = new TextDecoder('utf-8').decode(r.stdout).split('\0').filter(Boolean);
  }
  return tracked;
};
const pick = (pattern) => {
  const file = trackedFiles().find((f) => pattern.test(f));
  assert.ok(file, `a tracked file matches ${pattern}`);
  return file;
};

test('every step of the plan names a crate of the real metadata', () => {
  const { crates: all } = realContext().context;
  for (const [step, matches] of Object.entries(mod.STEPS)) assert.ok(all.some(matches), step);
  assert.ok(all.filter(mod.STEPS.construct).length > 30, 'the Construct crates were found');
});

test('a step that names no crate of the metadata (a crate renamed or moved) stops the plan', () => {
  const { metas } = realContext();
  const lines = metas.map((m) => JSON.stringify({ ...m, packages: m.packages.filter((p) => p.name !== 'geom-solidcore') }));
  assert.throws(() => mod.context(lines), /the step solidcore names no crate/);
});

// The command line, as the job runs it: a line a step for $GITHUB_OUTPUT, the reasons on stderr,
// and the plan added to the summary.
test("the command line prints the job's outputs and says why each crate was chosen", () => {
  const { file } = realContext();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rust-targets-'));
  // `changed`: the names, NUL between them as `git diff -z` gives them; null: no --changed.
  const run = (changed, extra = []) => {
    if (changed) fs.writeFileSync(path.join(dir, 'changed.txt'), `${changed.join('\0')}\0`);
    const named = changed ? ['--changed', path.join(dir, 'changed.txt')] : [];
    const args = [modPath, ...named, '--metadata', file, '--summary', path.join(dir, 'summary.md'), ...extra];
    const r = spawnSync(process.execPath, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
    return { out: Object.fromEntries(r.stdout.trim().split('\n').map((l) => l.split(/=(.*)/s).slice(0, 2))), err: r.stderr };
  };
  try {
    const leaf = run([`${C}crates/construct-cli/src/main.rs`, `${C}crates/construct-cli/tests/say "hi" in caf\u00e9.rs`]);
    assert.deepEqual(Object.keys(leaf.out), ['everything', ...Object.keys(mod.STEPS)]);
    assert.equal(leaf.out.everything, 'false');
    assert.ok(leaf.out.construct.split(' ').includes('construct-cli'), leaf.out.construct);
    assert.equal(leaf.out.server, '');
    assert.match(leaf.err, /2 paths changed/);
    assert.match(leaf.err, /construct-cli: projects\/spare-construct\/crates\/construct-cli\/src\/main\.rs changed/);
    const all = run(['Cargo.lock']);
    assert.equal(all.out.everything, 'true');
    assert.equal(all.out.server, 'spare-server');
    assert.match(fs.readFileSync(path.join(dir, 'summary.md'), 'utf8'), /## The Rust tests this change reaches/);
    // A push to main: every step on all its crates, whatever changed.
    const push = run(null, ['--everything', 'a push to main']);
    assert.equal(push.out.everything, 'true');
    assert.equal(push.out.store, 'kit-store-tikv');
    assert.equal(push.out.construct.split(' ').length, realContext().context.crates.filter(mod.STEPS.construct).length);
    assert.match(push.err, /Every step runs on all its crates: a push to main/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

// The test that fails when a crate a change reaches is left out (or one it does not reach is put
// in): for every crate of the real metadata, a change to its code reaches exactly the crates that
// cargo metadata says depend on it, at any depth, and the crates whose tests use one of those, and
// besides those only crates that joined for a feature. The dependencies are read here straight from
// cargo's own JSON, not through select.mjs.
test("a change to any real crate reaches exactly what cargo metadata says depends on it", () => {
  const { metas, context } = realContext();
  const base = metas[0].workspace_root.split(path.sep).join('/').replace(/\/?$/, '/');
  const dirOf = (p) => `${p.split(path.sep).join('/').slice(base.length).replace(/\/?$/, '/')}`;
  const packages = metas.flatMap((m) => m.packages).map((p) => ({
    name: p.name,
    dir: dirOf(path.posix.dirname(p.manifest_path.split(path.sep).join('/'))),
    uses: p.dependencies.filter((d) => d.path).map((d) => ({ dir: dirOf(d.path), dev: d.kind === 'dev' })),
  }));
  assert.equal(packages.length, context.crates.length);
  let checked = 0;
  for (const changedCrate of packages) {
    const want = new Set([changedCrate.dir]);
    for (let grew = true; grew; ) {
      grew = false;
      for (const p of packages) {
        if (!want.has(p.dir) && p.uses.some((u) => !u.dev && want.has(u.dir))) {
          want.add(p.dir);
          grew = true;
        }
      }
    }
    const closure = new Set(want);
    for (const p of packages) if (p.uses.some((u) => u.dev && closure.has(u.dir))) want.add(p.dir);
    const got = mod.plan([`${changedCrate.dir}src/a_changed_file.rs`], context);
    assert.equal(got.everything.length, 0, changedCrate.name);
    const wanted = packages.filter((p) => want.has(p.dir)).map((p) => p.name).sort();
    const joined = (p) => got.why.get(p.dir).every((w) => /^it switches on .+, which the chosen crates' build leaves off$/.test(w));
    const reached = packages.filter((p) => got.why.has(p.dir) && (want.has(p.dir) || !joined(p))).map((p) => p.name).sort();
    assert.deepEqual(reached, wanted, `a change to ${changedCrate.name}`);
    checked += 1;
  }
  assert.ok(checked > 100, `${checked} crates checked`);
});

test('real changes reach the crates they should', () => {
  const { context } = realContext();
  const e = (s) => s.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&');
  const under = (folder, rest) => new RegExp(`^${e(folder)}${rest}$`);
  // A file the register names, which the server's kernel tests read.
  const named = context.reads.find((r) => r.by === `${C}server/tests/kernel.rs` && r.at.startsWith(`${C}server/shapes-kernel/`));
  assert.ok(named, 'the register names a file of the kernel package');
  const cases = [
    [under(`${C}crates/construct-cli/src/`, '.+\\.rs'), ['construct-cli'], []],
    [under(`${C}crates/construct-params/src/`, '.+\\.rs'), ['construct-params', 'construct-walls', 'construct-api', 'spare-server', 'construct-shapes-kernel'], ['construct-transport', 'kit-store-tikv', 'geom-solidcore']],
    [under('projects/kit/crates/kit-core/src/', '.+\\.rs'), ['kit-core', 'kit-store-tikv', 'kit-accounts', 'spare-server', 'construct-model'], []],
    [under(`${SOLIDCORE}src/`, '.+\\.rs'), ['geom-solidcore', 'spare-server', 'construct-shapes-kernel'], ['construct-regen']],
    [under(`${C}crates/construct-shapes/src/`, '.+\\.rs'), ['construct-shapes', 'construct-shapes-kernel'], ['spare-server']],
    [under(B, 'two_browsers[^/]*\\.mjs'), [], ['spare-server']],
    [under(B, 'same_bytes\\.mjs'), ['construct-shapes-kernel'], ['spare-server']],
    [under(`${C}app/tools/`, '.+\\.js'), ['spare-server'], ['construct-regen']],
    [under(`${C}app/core/`, '.+\\.js'), ['spare-server'], []],
    [under(`${C}app/`, '[^/]+\\.html'), ['spare-server'], []],
    [under('design/ribbon/', '.+\\.js'), ['spare-server'], []],
    [under('design/vendor/', '[^/]+/README\\.md'), ['spare-server'], []],
    [under(`${C}demo/workshop/`, '.+\\.js'), ['spare-server'], []],
    [under(`${C}library/`, '.+\\.json'), ['construct-families', 'spare-server'], []],
    [under(`${C}crates/construct-regen/tests/kernel_suite/`, '.+\\.rs'), ['construct-regen', 'spare-server'], []],
    [new RegExp(`^${e(named.at)}$`), ['construct-shapes-kernel', 'spare-server'], []],
    [under('tools/transport-truth/', '.+\\.json'), ['construct-api', 'construct-cli', 'construct-transport'], ['construct-regen']],
    [under(`${C}server/scripts/`, '.+\\.sh'), ['spare-server', 'kit-store-tikv'], []],
    [under(`${C}crates/construct-api/policy/`, '.+'), ['construct-api', 'spare-server'], ['construct-regen']],
    [under(`${C}crates/construct-api/src/cloud/`, '.+\\.rs'), ['construct-api', 'spare-server'], []],
    [under(`${C}notes/`, '.+\\.md'), [], ['spare-server']],
  ];
  for (const [pattern, has, hasNot] of cases) {
    const file = pick(pattern);
    const r = realPlan([file]);
    assert.equal(r.everything.length, 0, `${file}: ${r.everything.join('; ')}`);
    for (const name of has) assert.ok(r.reached.includes(name), `${file} reaches ${name}`);
    for (const name of hasNot) assert.ok(!r.reached.includes(name), `${file} does not reach ${name}`);
    if (!has.length) assert.deepEqual(r.reached, [], file);
  }
});

test('the real shared files and every build script run every step', () => {
  const scripts = realContext().context.crates.map((c) => c.buildScript).filter(Boolean);
  assert.ok(scripts.length >= 2, 'the build scripts were found');
  for (const file of ['Cargo.lock', 'rust-toolchain.toml', '.github/workflows/construct-server.yml', ...scripts]) {
    assert.ok(fs.existsSync(path.join(root, file)), `${file} is where this test expects it`);
    assert.ok(realPlan([file]).everything.length > 0, file);
  }
});

test('each real clippy, rustfmt or toolchain setting below the root reaches every crate under its folder', () => {
  const { crates: all } = realContext().context;
  const settings = trackedFiles().filter((f) => f.includes('/') && mod.CONFIG.test(f));
  assert.ok(settings.includes(`${C}clippy.toml`), "Construct's clippy setting was found");
  for (const file of settings) {
    const folder = file.slice(0, file.lastIndexOf('/') + 1);
    const r = realPlan([file]);
    assert.equal(r.everything.length, 0, file);
    for (const c of all.filter((x) => x.dir.startsWith(folder))) assert.ok(r.why.has(c.dir), `${file} reaches ${c.name}`);
  }
});

// A change to construct-shapes reaches only it and the kernel package, but its build compiles
// construct-regen, whose feature `server` other Construct crates switch on: those join, so regen is
// built as it is when every Construct crate is built together.
test("a change to construct-shapes brings in the crates that switch on construct-regen's server feature", () => {
  const { crates: all } = realContext().context;
  const regen = all.find((c) => c.name === 'construct-regen');
  const enablers = all.filter((c) => c !== regen && mod.STEPS.construct(c) && c.edges.some((e) => e.dir === regen.dir && e.features.includes('server')));
  assert.ok(enablers.length > 0, 'a Construct crate switches on the feature server of construct-regen');
  const r = realPlan([pick(new RegExp(`^${C}crates/construct-shapes/src/.+\\.rs$`))]);
  for (const c of enablers) {
    assert.ok(r.why.has(c.dir), `${c.name} joins`);
    assert.ok(r.why.get(c.dir).some((w) => /switches on .*construct-regen/.test(w)), `${c.name}: ${r.why.get(c.dir)}`);
  }
  // regen, which the change does not reach, is built with all its features as before, server among them.
  assert.ok(!r.why.get(regen.dir).some((w) => /changed|depends on/.test(w)), 'regen is not reached by the change itself');
  assert.match(r.why.get(regen.dir).join('; '), /its own feature server/);
});

// Every path outside its own crate a Rust source names is under a row of READS for that source (or
// the source is in NOT_READS with the reason it reads nothing): the sources of every crate a step
// tests, and the code (not the tests) of every crate those build with.
test('every path outside its crate a real Rust source reads is under a row of READS for it', () => {
  const { crates: all } = realContext().context;
  const byDir = new Map(all.map((c) => [c.dir, c]));
  const tested = all.filter((c) => Object.values(mod.STEPS).some((m) => m(c)));
  const built = new Set();
  const queue = tested.flatMap((c) => [...c.deps, ...c.devDeps]);
  while (queue.length) {
    const d = queue.shift();
    if (built.has(d)) continue;
    built.add(d);
    queue.push(...(byDir.get(d)?.deps ?? []));
  }
  const exempt = new Set(mod.NOT_READS.map((r) => r.file));
  const deepest = all.map((c) => c.dir).sort((a, b) => b.length - a.length);
  const exists = (p) => {
    const at = fs.statSync(path.join(root, p), { throwIfNoEntry: false });
    return at ? (at.isDirectory() ? 'folder' : 'file') : undefined;
  };
  const unread = [];
  let read = 0;
  for (const c of all) {
    const whole = tested.includes(c);
    if (!whole && !built.has(c.dir)) continue;
    for (const f of fs.readdirSync(path.join(root, c.dir), { recursive: true })) {
      const file = `${c.dir}${f.split(path.sep).join('/')}`;
      if (!file.endsWith('.rs') || /\/(node_modules|target)\//.test(file)) continue;
      if (deepest.find((d) => file.startsWith(d)) !== c.dir) continue;
      if (!whole && /^(tests|benches|examples)\//.test(file.slice(c.dir.length))) continue;
      read += 1;
      if (exempt.has(file)) continue;
      for (const p of mod.unreadOutside(file, c.dir, fs.readFileSync(path.join(root, file), 'utf8'), mod.READS, exists)) unread.push(`${file}: ${p}`);
    }
  }
  assert.ok(read > 500, `${read} sources read`);
  assert.deepEqual(unread, [], 'paths Rust sources read outside their crate, under no row of READS for them');
});

test('the change is read with git diff -z: a name with a quote or a letter outside ASCII is placed as it is', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rust-targets-git-'));
  const git = (args, input) => {
    // core.protectNTFS: Windows' git refuses a name with a quote in its index; the test writes no file.
    const r = spawnSync('git', ['-c', 'user.name=plan', '-c', 'user.email=plan@example.invalid', '-c', 'core.protectNTFS=false', ...args], {
      cwd: dir,
      input,
      encoding: 'utf8',
    });
    assert.equal(r.status, 0, `git ${args.join(' ')}: ${r.stderr}`);
    return r.stdout.trim();
  };
  try {
    git(['init', '-q']);
    const blob = git(['hash-object', '-w', '--stdin'], 'x\n');
    // A file moved from one crate to another reaches both: both names are read, not the rename.
    const from = `${C}crates/construct-walls/src/moved.rs`;
    const to = `${C}crates/construct-cli/src/moved.rs`;
    git(['update-index', '--add', '--cacheinfo', '100644', blob, from]);
    const base = git(['commit-tree', git(['write-tree']), '-m', 'base']);
    git(['update-index', '--force-remove', from]);
    const names = [`${C}crates/construct-cli/src/caf\u00e9.rs`, `${C}crates/construct-cli/tests/say "hi".rs`];
    for (const name of [...names, to]) git(['update-index', '--add', '--cacheinfo', '100644', blob, name]);
    const head = git(['commit-tree', git(['write-tree']), '-p', base, '-m', 'head']);
    // Without -z git quotes both names, and neither would place; and it finds the move.
    assert.match(git(['-c', 'core.quotepath=true', 'diff', '--name-only', base, head]), /^"/);
    assert.ok(!git(['-c', 'diff.renames=true', 'diff', '--name-only', base, head]).includes(from));
    const changed = mod.changedFiles(base, head, dir);
    assert.deepEqual([...changed].sort(), [...names, from, to].sort());
    const r = realPlan(changed);
    assert.equal(r.everything.length, 0, r.everything.join('; '));
    assert.ok(r.reached.includes('construct-walls'));
    assert.ok(r.reached.includes('construct-cli'));
    const cli = r.why.get(`${C}crates/construct-cli/`);
    assert.deepEqual(cli.filter((w) => w.endsWith(' changed')).sort(), [...names, to].map((n) => `${n} changed`).sort(), cli.join('; '));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('every row of READS and NOT_READS names files that exist', () => {
  for (const r of mod.READS) {
    if (r.by) assert.ok(fs.existsSync(path.join(root, r.by)), r.by);
    for (const p of [...r.reads, ...(r.register ? [r.register] : [])]) {
      if (r.built?.includes(p)) continue;
      assert.ok(fs.existsSync(path.join(root, p)), `${r.by ?? r.crate} reads ${p}`);
    }
  }
  for (const r of mod.NOT_READS) assert.ok(fs.existsSync(path.join(root, r.file)), r.file);
});

// The browser test's files reach no crate, unless a row of READS says one reads them: so a Rust
// source that names one is in a crate with that row (each source is checked in the crate that holds
// it, the deepest).
test('a Rust source that names a file of the browser test folder is in a crate READS says reads it', () => {
  const { crates: all, reads } = realContext().context;
  const deepest = all.map((c) => c.dir).sort((a, b) => b.length - a.length);
  const unread = [];
  let sources = 0;
  for (const c of all) {
    for (const f of fs.readdirSync(path.join(root, c.dir), { recursive: true })) {
      const file = `${c.dir}${f.split(path.sep).join('/')}`;
      if (!file.endsWith('.rs') || /\/(node_modules|target)\//.test(file)) continue;
      if (deepest.find((d) => file.startsWith(d)) !== c.dir) continue;
      sources += 1;
      const text = fs.readFileSync(path.join(root, file), 'utf8');
      if (text.includes('two_browsers')) unread.push(`${file}: two_browsers`);
      for (const m of text.matchAll(/tests\/browser(?:\/([\w.-]+))?/g)) {
        const named = `${B}${m[1] ?? ''}`;
        const read = reads.some((r) => r.dir === c.dir && (r.at === named || (r.at.endsWith('/') && named.startsWith(r.at))));
        if (!read) unread.push(`${file}: ${named}`);
      }
    }
  }
  assert.ok(sources > 500, `${sources} sources read`);
  assert.deepEqual([...new Set(unread)], []);
});

// The workflow: every crate a step builds or tests with is in its paths, and it reads every output.

test("every crate a step builds or tests with is in the workflow's paths", () => {
  const { crates: all, inWorkflow } = realContext().context;
  const byDir = new Map(all.map((c) => [c.dir, c]));
  const need = new Set();
  const queue = all.filter((c) => Object.values(mod.STEPS).some((m) => m(c))).flatMap((c) => [c.dir, ...c.deps, ...c.devDeps]);
  while (queue.length) {
    const d = queue.shift();
    if (need.has(d)) continue;
    need.add(d);
    queue.push(...(byDir.get(d)?.deps ?? []));
  }
  const outside = [...need].filter((d) => !inWorkflow(`${d}Cargo.toml`) || !inWorkflow(`${d}src/lib.rs`));
  assert.deepEqual(outside, []);
});

test('the workflow runs the plan on pull requests and pushes to main, and reads every step it plans', () => {
  const text = fs.readFileSync(path.join(root, '.github/workflows/construct-server.yml'), 'utf8');
  const workflow = YAML.parse(text);
  const jobs = workflow.jobs;
  const planJob = jobs['rust-plan'];
  assert.ok(planJob, 'the job rust-plan');
  // It runs on every event the workflow runs on: a pull request, a push to main, a run by hand.
  assert.equal(planJob.if, undefined);
  assert.deepEqual(Object.keys(workflow.on).sort(), ['pull_request', 'push', 'workflow_dispatch']);
  assert.deepEqual(workflow.on.push.branches, ['main']);
  // A pull request plans the change its merge commit makes, as `git diff -z` names it (--base,
  // --head); a push to main, every crate; a run by hand, none (the browser sections only).
  const choose = planJob.steps.find((s) => s.id === 'plan').run;
  assert.match(
    choose,
    /^if \[ "\$GITHUB_EVENT_NAME" = pull_request \]; then\n {2}test "\$\(git rev-list --parents -n 1 HEAD \| wc -w\)" = 3\n {2}set -- --base HEAD\^1 --head HEAD\nelif \[ "\$GITHUB_EVENT_NAME" = push \]; then\n {2}set -- --everything "[^"]+"\nelse\n(?: {2}#.*\n)? {2}: >"\$RUNNER_TEMP\/nothing"\n {2}set -- --changed "\$RUNNER_TEMP\/nothing"\nfi\nnode rust_targets\.mjs "\$@" /m,
  );
  assert.doesNotMatch(choose, /git diff/);
  for (const step of ['everything', ...Object.keys(mod.STEPS)]) {
    assert.ok(planJob.outputs[step], `rust-plan has the output ${step}`);
    if (step !== 'everything') assert.ok(text.includes(`needs.rust-plan.outputs.${step}`), `a job reads the output ${step}`);
  }
  // Each job runs when the plan chose a crate for any step it holds, on a pull request or a push: its
  // `if` is exactly these outputs, any one of them not empty, and it reads no other.
  const runsOn = {
    crates: ['construct'],
    transport: ['transport'],
    kernel: ['server'],
    'kernel-browser': ['solidcore'],
    checklist: ['server', 'services', 'store'],
    'checklist-kernel': ['server', 'shapes-kernel', 'store'],
  };
  for (const [name, outputs] of Object.entries(runsOn)) {
    const job = jobs[name];
    assert.deepEqual([job.needs].flat(), ['rust-plan'], `${name} waits for the plan`);
    const terms = job.if.split(' || ').sort();
    assert.deepEqual(terms, outputs.map((o) => `needs.rust-plan.outputs.${o} != ''`).sort(),`${name} runs when the plan chose ${outputs.join(' or ')}`);
    const read = new Set([...JSON.stringify({ ...job, if: '' }).matchAll(/needs\.rust-plan\.outputs\.([\w-]+)/g)].map((m) => m[1]));
    for (const o of read) assert.ok(outputs.includes(o), `${name} reads ${o}, which its if leaves out`);
  }
  // The crates of the steps of ALL_FEATURES are built with all their features, and no other's: the
  // crates job's, which runs on the step construct.
  const allFeatures = Object.keys(jobs).filter((name) => JSON.stringify(jobs[name].steps ?? []).includes('--all-features'));
  assert.deepEqual(allFeatures, ['crates']);
  assert.deepEqual(mod.ALL_FEATURES, runsOn.crates);
});
