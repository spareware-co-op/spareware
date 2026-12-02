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
    `${C}clippy.toml`,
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
});

// 7. Crate metadata: dev-dependencies and build scripts, with `dev`.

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
          { name: 'construct-params', path: '/r/projects/spare-construct/crates/construct-params', kind: null },
          { name: 'construct-gen', path: '/r/projects/spare-construct/crates/construct-gen', kind: 'build' },
          { name: 'construct-walls', path: '/r/projects/spare-construct/crates/construct-walls', kind: 'dev' },
          { name: 'serde', kind: 'dev' },
        ],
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
    },
  ]);
  assert.deepEqual(Object.keys(cratesFromMetadata([JSON.stringify(meta)])[0]), ['name', 'dir', 'deps']);
});

// 8. The real repository: its crates, its sources and the workflow.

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
  const run = (changed) => {
    fs.writeFileSync(path.join(dir, 'changed.txt'), `${changed.join('\n')}\n`);
    const args = [modPath, '--changed', path.join(dir, 'changed.txt'), '--metadata', file, '--summary', path.join(dir, 'summary.md')];
    const r = spawnSync(process.execPath, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
    return { out: Object.fromEntries(r.stdout.trim().split('\n').map((l) => l.split(/=(.*)/s).slice(0, 2))), err: r.stderr };
  };
  try {
    const leaf = run([`${C}crates/construct-cli/src/main.rs`]);
    assert.deepEqual(Object.keys(leaf.out), ['everything', ...Object.keys(mod.STEPS)]);
    assert.equal(leaf.out.everything, 'false');
    assert.equal(leaf.out.construct, 'construct-cli');
    assert.equal(leaf.out.server, '');
    assert.match(leaf.err, /construct-cli: projects\/spare-construct\/crates\/construct-cli\/src\/main\.rs changed/);
    const all = run(['Cargo.lock']);
    assert.equal(all.out.everything, 'true');
    assert.equal(all.out.server, 'spare-server');
    assert.match(fs.readFileSync(path.join(dir, 'summary.md'), 'utf8'), /## The Rust tests this change reaches/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

// The test that fails when a crate a change reaches is left out (or one it does not reach is put
// in): for every crate of the real metadata, a change to its code reaches exactly the crates that
// cargo metadata says depend on it, at any depth, and the crates whose tests use one of those. The
// dependencies are read here straight from cargo's own JSON, not through select.mjs.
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
    const reached = packages.filter((p) => got.why.has(p.dir)).map((p) => p.name).sort();
    assert.deepEqual(reached, wanted, `a change to ${changedCrate.name}`);
    checked += 1;
  }
  assert.ok(checked > 100, `${checked} crates checked`);
});

test('real changes reach the crates they should', () => {
  const cases = [
    [`${C}crates/construct-cli/src/main.rs`, ['construct-cli'], []],
    [`${C}crates/construct-params/src/lib.rs`, ['construct-params', 'construct-walls', 'construct-api', 'spare-server', 'construct-shapes-kernel'], ['construct-transport', 'kit-store-tikv', 'geom-solidcore']],
    ['projects/kit/crates/kit-core/src/lib.rs', ['kit-core', 'kit-store-tikv', 'kit-accounts', 'spare-server', 'construct-model'], []],
    [`${SOLIDCORE}src/lib.rs`, ['geom-solidcore', 'spare-server', 'construct-shapes-kernel'], ['construct-regen']],
    [`${C}crates/construct-shapes/src/lib.rs`, ['construct-shapes', 'construct-shapes-kernel'], ['spare-server']],
    [`${B}two_browsers.mjs`, [], ['spare-server']],
    [`${B}same_bytes.mjs`, ['construct-shapes-kernel'], ['spare-server']],
    [`${C}app/tools/architecture/wall.js`, ['spare-server'], ['construct-regen']],
    [`${C}app/core/frame.js`, ['spare-server'], []],
    [`${C}app/head.html`, ['spare-server'], []],
    ['design/ribbon/ribbon.js', ['spare-server'], []],
    ['design/vendor/three-0.170.0/README.md', ['spare-server'], []],
    [`${C}demo/workshop/js/build.js`, ['spare-server'], []],
    [`${C}library/doors-windows/fixed-window.json`, ['construct-doorgen', 'construct-regen', 'construct-families', 'spare-server'], []],
    [`${C}crates/construct-regen/tests/kernel_suite/mod.rs`, ['construct-regen', 'spare-server'], []],
    [`${C}server/shapes-kernel/tests/package.rs`, ['construct-shapes-kernel', 'spare-server'], []],
    ['tools/transport-truth/expected/api-ui.json', ['construct-api', 'construct-cli', 'construct-transport'], ['construct-regen']],
    [`${C}server/scripts/run-checklist.sh`, ['spare-server', 'kit-store-tikv'], []],
    [`${C}crates/construct-api/policy/access.cedar`, ['construct-api', 'spare-server'], ['construct-regen']],
    [`${C}notes/A02-entity-store.md`, [], ['spare-server']],
  ];
  for (const [file, has, hasNot] of cases) {
    assert.ok(fs.existsSync(path.join(root, file)), `${file} is where this test expects it`);
    const r = realPlan([file]);
    assert.equal(r.everything.length, 0, `${file}: ${r.everything.join('; ')}`);
    for (const name of has) assert.ok(r.reached.includes(name), `${file} reaches ${name}`);
    for (const name of hasNot) assert.ok(!r.reached.includes(name), `${file} does not reach ${name}`);
    if (!has.length) assert.deepEqual(r.reached, [], file);
  }
});

test('the real shared files run every step', () => {
  for (const file of ['Cargo.lock', 'rust-toolchain.toml', `${C}server/build.rs`, `${C}crates/construct-styles/build.rs`, `${C}clippy.toml`, '.github/workflows/construct-server.yml']) {
    assert.ok(fs.existsSync(path.join(root, file)), `${file} is where this test expects it`);
    assert.ok(realPlan([file]).everything.length > 0, file);
  }
});

// Every Rust source that names a path outside its own crate is a row of READS (or is named in
// NOT_READS with the reason it reads nothing): the sources of every crate a step tests, and the code
// (not the tests) of every crate those build with.
test('every Rust source that names a path outside its crate is a row of READS', () => {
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
  const allowed = new Set([...mod.READS.map((r) => r.by).filter(Boolean), ...mod.NOT_READS.map((r) => r.file)]);
  const unlisted = [];
  let read = 0;
  for (const c of all) {
    const whole = tested.includes(c);
    if (!whole && !built.has(c.dir)) continue;
    for (const f of fs.readdirSync(path.join(root, c.dir), { recursive: true })) {
      const file = `${c.dir}${f.split(path.sep).join('/')}`;
      if (!file.endsWith('.rs') || file.includes('/node_modules/') || file.includes('/target/')) continue;
      if (!whole && /^(tests|benches|examples)\//.test(file.slice(c.dir.length))) continue;
      read += 1;
      const found = mod.outsideNames(fs.readFileSync(path.join(root, file), 'utf8'));
      if (found.length && !allowed.has(file)) unlisted.push(`${file}: ${found[0]}`);
    }
  }
  assert.ok(read > 500, `${read} sources read`);
  assert.deepEqual(unlisted, [], 'Rust sources that read outside their crate, in no row of READS');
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

test('the workflow runs the plan on pull requests and reads every step it plans', () => {
  const text = fs.readFileSync(path.join(root, '.github/workflows/construct-server.yml'), 'utf8');
  const jobs = YAML.parse(text).jobs;
  const planJob = jobs['rust-plan'];
  assert.ok(planJob, 'the job rust-plan');
  assert.equal(planJob.if, "github.event_name == 'pull_request'");
  for (const step of ['everything', ...Object.keys(mod.STEPS)]) {
    assert.ok(planJob.outputs[step], `rust-plan has the output ${step}`);
    if (step !== 'everything') assert.ok(text.includes(`needs.rust-plan.outputs.${step}`), `a job reads the output ${step}`);
  }
  // Each job runs when the plan chose a crate for any step it holds: its `if` is the pull request and
  // exactly these outputs, any one of them not empty, and it reads no other.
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
    const when = job.if.match(/^github\.event_name == 'pull_request' && \((.*)\)$|^github\.event_name == 'pull_request' && (.*)$/);
    assert.ok(when, `${name}: ${job.if}`);
    const terms = (when[1] ?? when[2]).split(' || ').sort();
    assert.deepEqual(terms, outputs.map((o) => `needs.rust-plan.outputs.${o} != ''`).sort(),`${name} runs when the plan chose ${outputs.join(' or ')}`);
    const read = new Set([...JSON.stringify({ ...job, if: '' }).matchAll(/needs\.rust-plan\.outputs\.([\w-]+)/g)].map((m) => m[1]));
    for (const o of read) assert.ok(outputs.includes(o), `${name} reads ${o}, which its if leaves out`);
  }
});
