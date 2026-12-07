// The tests of select.mjs, which chooses the browser sections a change runs: `node --test
// select.test.mjs` (Node's own test runner). The workflow's plan job runs them before it plans.
//
// SELECT_UNDER_TEST=<path> runs them against another copy of select.mjs (an older one, to show a
// test fails there); by default they test the select.mjs beside this file.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import YAML from 'yaml';

const here = path.dirname(fileURLToPath(import.meta.url));
const mod = await import(pathToFileURL(path.resolve(here, process.env.SELECT_UNDER_TEST ?? './select.mjs')).href);
const { stateName } = await import(pathToFileURL(path.join(path.dirname(path.resolve(here, process.env.SELECT_UNDER_TEST ?? './select.mjs')), 'sections.mjs')).href);
const root = path.resolve(here, '../../../../..');
// The real test, as the one module it runs as (helpers.mjs and the files in sections/, parts.mjs).
const { fromDisk } = await import(pathToFileURL(path.join(here, 'parts.mjs')).href);
const realTest = () => fromDisk(here).text;
const C = 'projects/spare-construct/';

// A test of a few sections, each `[label, covers, body]`.
const testText = (sections, prelude = 'const check = (ok) => ok;\n') =>
  `${prelude}${sections
    .map(([label, covers, body = '']) => `console.log('\\n   ${label}');\n// Covers: ${covers}\n${body}\n`)
    .join('')}console.log('\\n   The browser checks passed.');\n`;

// The sections chosen and the runs planned, whichever select.mjs is under test.
function plan({ base, head, changed = [], context = {}, saved = () => true }) {
  const b = base === null ? null : mod.read(base);
  const h = mod.read(head);
  const chosen = mod.choose(b, h, changed, context);
  const labels = [...chosen.keys()].sort((x, y) => x - y).map((i) => h.sections[i].label);
  const last = h.sections.at(-1).label;
  // A run as [start, end]: a run of this select.mjs goes on to the end of the test; an older one
  // said where it stopped.
  const runs = mod.jobs(h.sections, chosen.keys(), saved).map((j) => [j.start, j.stop ?? last]);
  return { labels, runs, last };
}

const five = [
  ['S0', 'app/tools/a.js'],
  ['S1', 'app/tools/b.js', 'const one = 1;'],
  ['S2', 'app/tools/c.js', 'check(one);'],
  ['S3', 'app/tools/d.js'],
  ['S4', 'app/tools/e.js'],
];

// 1. Paths that no section names, and crates, run sections; never nothing.

test('a page file that no Covers line names runs every section', () => {
  const t = testText(five);
  const { labels } = plan({ base: t, head: t, changed: [`${C}app/tools/project/skipped.js`] });
  assert.deepEqual(labels, ['S0', 'S1', 'S2', 'S3', 'S4']);
});

test('a words-only change runs no section', () => {
  const t = testText(five);
  assert.deepEqual(plan({ base: t, head: t, changed: [`${C}README.md`, `${C}notes/CON-A1.md`] }).labels, []);
});

test("the Rust tests' plan and its tests run no section", () => {
  const t = testText(five);
  const changed = [`${C}server/tests/browser/rust_targets.mjs`, `${C}server/tests/browser/rust_targets.test.mjs`];
  assert.deepEqual(plan({ base: t, head: t, changed }).labels, []);
});

test("a path outside the workflow's own paths runs no section", () => {
  const t = testText(five);
  const inWorkflow = mod.workflowPaths(fs.readFileSync(path.join(root, '.github/workflows/construct-server.yml'), 'utf8'));
  assert.equal(inWorkflow(`${C}app/tools/project/skipped.js`), true);
  assert.equal(inWorkflow('projects/spare-office/crates/office-core/src/lib.rs'), false);
  const { labels } = plan({ base: t, head: t, changed: ['projects/spare-office/crates/office-core/src/lib.rs'], context: { inWorkflow } });
  assert.deepEqual(labels, []);
});

test('a change to a crate runs the sections that cover it or a crate that depends on it', () => {
  const t = testText([
    ['S0', 'app/tools/a.js'],
    ['S1', 'crates/construct-b/src/b.rs'],
    ['S2', 'app/tools/c.js'],
  ]);
  const crates = [
    { name: 'construct-a', dir: `${C}crates/construct-a/`, deps: [] },
    { name: 'construct-b', dir: `${C}crates/construct-b/`, deps: [`${C}crates/construct-a/`] },
  ];
  const { labels } = plan({ base: t, head: t, changed: [`${C}crates/construct-a/src/deep.rs`], context: { crates } });
  assert.deepEqual(labels, ['S1']);
});

test('a file a crate compiles in (include_str!) is a change to that crate', () => {
  const crates = [{ name: 'construct-doorgen', dir: `${C}crates/construct-doorgen/`, deps: [] }];
  const files = { [`${C}crates/construct-doorgen/src/template.rs`]: 'const T: &str = include_str!("../../../library/doors-windows/fixed-window.json");' };
  const included = mod.includedFiles(crates, () => Object.keys(files), (f) => files[f]);
  assert.deepEqual(included, { [`${C}library/doors-windows/fixed-window.json`]: [`${C}crates/construct-doorgen/`] });
  const t = testText([
    ['S0', 'app/tools/a.js'],
    ['S1', 'crates/construct-doorgen/'],
  ]);
  const { labels } = plan({ base: t, head: t, changed: [`${C}library/doors-windows/fixed-window.json`], context: { crates, included } });
  assert.deepEqual(labels, ['S1']);
});

test("the crates are read from cargo metadata: folders from the repository's root, no dev-dependencies", () => {
  const meta = {
    workspace_root: '/r',
    packages: [
      {
        name: 'construct-api',
        manifest_path: '/r/projects/spare-construct/crates/construct-api/Cargo.toml',
        dependencies: [
          { name: 'construct-regen', path: '/r/projects/spare-construct/crates/construct-regen', kind: null },
          { name: 'construct-build', path: '/r/projects/spare-construct/crates/construct-build', kind: 'build' },
          { name: 'construct-testing', path: '/r/projects/spare-construct/crates/construct-testing', kind: 'dev' },
          { name: 'serde', kind: null },
        ],
      },
    ],
  };
  const server = {
    workspace_root: '/r/projects/spare-construct/server',
    packages: [{ name: 'spare-server', manifest_path: '/r/projects/spare-construct/server/Cargo.toml', dependencies: [{ name: 'construct-api', path: '/r/projects/spare-construct/crates/construct-api', kind: null }] }],
  };
  assert.deepEqual(mod.cratesFromMetadata([JSON.stringify(meta), JSON.stringify(server), '']), [
    { name: 'construct-api', dir: `${C}crates/construct-api/`, deps: [`${C}crates/construct-regen/`, `${C}crates/construct-build/`] },
    { name: 'spare-server', dir: `${C}server/`, deps: [`${C}crates/construct-api/`] },
  ]);
});

// The paths the review found no section ran for, on the real test and its real Covers lines, with
// the crates as cargo metadata gives them (the parts of the graph these paths need).
test('the paths the review named each run a section, never none: those that name them, else every one', async (t) => {
  const real = realTest();
  const crate = (name, deps = []) => ({ name, dir: `${C}crates/${name}/`, deps: deps.map((d) => `${C}crates/${d}/`) });
  const crates = [
    crate('construct-model'),
    crate('construct-phases'),
    crate('construct-solver'),
    crate('construct-doorgen'),
    crate('construct-regen', ['construct-model', 'construct-solver', 'construct-doorgen']),
    crate('construct-api', ['construct-regen', 'construct-phases', 'construct-model']),
    { name: 'spare-server', dir: `${C}server/`, deps: [`${C}crates/construct-api/`] },
  ];
  const included = {
    [`${C}crates/construct-api/policy/access.cedar`]: [`${C}crates/construct-api/`],
    [`${C}crates/construct-api/policy/access.cedarschema`]: [`${C}crates/construct-api/`],
    [`${C}library/doors-windows/single-swing-door.json`]: [`${C}crates/construct-doorgen/`, `${C}crates/construct-regen/`],
  };
  for (const p of [
    'crates/construct-regen/src/arc/mod.rs',
    'crates/construct-regen/src/pass_plan.rs',
    'crates/construct-regen/src/seating.rs',
    'crates/construct-api/policy/access.cedar',
    'crates/construct-api/policy/access.cedarschema',
    'crates/construct-phases/src/lib.rs',
    'crates/construct-solver/src/lib.rs',
    'server/build.rs',
    'app/tools/project/skipped.js',
    'server/src/plan.rs',
    'library/doors-windows/single-swing-door.json',
  ]) {
    await t.test(p, () => {
      const { labels } = plan({ base: real, head: real, changed: [`${C}${p}`], context: { crates, included } });
      // A223: no longer every section because the server is built from it; each still runs one.
      assert.ok(labels.length > 0, `${p} chose no section`);
      const why = mod.choose(mod.read(real), mod.read(real), [`${C}${p}`], { crates, included });
      const all = labels.length === mod.read(real).sections.length;
      assert.ok(all || [...why.values()].every((words) => words.some((w) => w.startsWith('it covers '))), `${p}: ${labels.length} sections, not all of them named it`);
    });
  }
});

test('a Covers path that names nothing (moved or renamed) is reported', () => {
  const { sections } = mod.read(testText([['S0', 'app/tools/old-name.js app/tools/a.js']]));
  const missing = mod.missingCovers(sections, (p) => p !== `${C}app/tools/old-name.js`);
  assert.deepEqual(missing, ['S0: app/tools/old-name.js']);
});

// 2. What a section changes reaches the sections after it: one run, from the first to the end.

test('a change in one section runs it and every section after it, in one run', () => {
  const head = testText(five.map((s) => (s[0] === 'S2' ? [s[0], s[1], `${s[2]}\ncheck(2);`] : s)));
  const { labels, runs, last } = plan({ base: testText(five), head });
  assert.deepEqual(labels, ['S2']);
  assert.deepEqual(runs, [['S2', last]]);
});

test('a value a section newly adds reaches the section that uses it, in the same run', () => {
  const head = testText(five.map((s) => (s[0] === 'S3' ? [s[0], s[1], 'const fresh = 3;'] : s[0] === 'S4' ? [s[0], s[1], 'check(fresh);'] : s)));
  const { labels, runs, last } = plan({ base: testText(five), head });
  assert.deepEqual(labels, ['S3', 'S4']);
  assert.deepEqual(runs, [['S3', last]]);
});

test('removing a section runs the section after it', () => {
  const { labels, runs, last } = plan({ base: testText(five), head: testText(five.filter((s) => s[0] !== 'S3')) });
  assert.deepEqual(labels, ['S4']);
  assert.deepEqual(runs, [['S4', last]]);
});

test('moving a section runs the sections whose section before changed', () => {
  const moved = [five[0], five[2], five[1], five[3], five[4]];
  const { labels, runs, last } = plan({ base: testText(five), head: testText(moved) });
  assert.deepEqual(labels, ['S2', 'S1', 'S3']);
  assert.deepEqual(runs, [['S2', last]]);
});

test('a section with no saved state before it starts the run at the nearest one that has', () => {
  const head = testText(five.map((s) => (s[0] === 'S3' ? [s[0], s[1], 'check(3);'] : s)));
  const saved = (name) => name !== stateName('S2');
  const { runs, last } = plan({ base: testText(five), head, saved });
  assert.deepEqual(runs, [['S2', last]]);
});

// 3. Helpers: names from the test before and after the change, and helpers that call helpers.

test('removing a helper runs the sections that still call it', () => {
  const base = testText(five);
  const head = testText(five.map((s) => (s[0] === 'S1' ? [s[0], s[1], ''] : s)));
  assert.ok(plan({ base, head }).labels.includes('S2'));
});

test('renaming a helper runs the sections that call the old name', () => {
  const base = testText(five);
  const head = testText(five.map((s) => (s[0] === 'S1' ? [s[0], s[1], 'const uno = 1;'] : s)));
  assert.ok(plan({ base, head }).labels.includes('S2'));
});

test('a changed helper reaches the sections that call it through another helper', () => {
  const real = realTest();
  const was = "const toArchitecture = async (page) => {\n  await page.click('#b-disc');";
  assert.ok(real.includes(was), 'toArchitecture is where this test expects it');
  const head = real.replace(was, "const toArchitecture = async (page) => {\n  await page.click('#b-disc'); // changed");
  const { labels } = plan({ base: real, head });
  for (const label of ['Move, copy, rotate, mirror and array', "Doors at a wall's top, end and height"]) {
    const section = mod.read(real).sections.find((s) => s.label === label);
    assert.ok(section && !/toArchitecture/.test(section.text) && /cwHome/.test(section.text), `${label} calls toArchitecture only through cwHome`);
    assert.ok(labels.includes(label), `${label} is chosen`);
  }
});

// 4. The data the test starts from: a change to it runs every section from the seed.

test('a change to the seed runs the whole test from the seed, in one run', () => {
  const t = testText(five);
  const { labels, runs, last } = plan({ base: t, head: t, changed: [`${C}server/src/seed.rs`] });
  assert.equal(labels.length, 5);
  assert.deepEqual(runs, [['S0', last]]);
});

// The test's own files: a section's file is read section by section, as its text; helpers.mjs and
// the runners are the stack every section runs on.

test("a change to a section's file runs that section; to helpers.mjs or a runner, every section", () => {
  const base = testText(five);
  const head = testText(five.map((s) => (s[0] === 'S2' ? [s[0], s[1], 'check(true);'] : s)));
  assert.deepEqual(plan({ base, head, changed: [`${C}server/tests/browser/sections/0030-s2.mjs`] }).labels, ['S2']);
  for (const file of ['helpers.mjs', 'two_browsers.mjs', 'parts.mjs', 'sections.mjs']) {
    const t = testText(five);
    assert.equal(plan({ base: t, head: t, changed: [`${C}server/tests/browser/${file}`] }).labels.length, 5, file);
  }
  const t = testText(five);
  assert.deepEqual(plan({ base: t, head: t, changed: [`${C}server/tests/browser/split.mjs`] }).labels, [], 'the script that cut the test runs in no section');
});

// The page modules: a change to one runs the sections that cover it or a module that brings it in.

test('a module is followed through the modules that import its names, never through a bare import', () => {
  const files = {
    'p/a.js': "import { x } from './b.js';\nimport './c.js';\nexport { y } from './d.js';\nexport * from './e.js';\nconst f = await import('./f.js');\nimport z from 'pkg';",
    'p/b.js': '',
  };
  assert.deepEqual(mod.moduleImports(Object.keys(files), (f) => files[f]), { 'p/a.js': ['p/b.js', 'p/d.js', 'p/e.js', 'p/f.js'], 'p/b.js': [] });
  assert.deepEqual(mod.importersOf('p/z.js', { 'p/a.js': ['p/b.js'], 'p/b.js': ['p/z.js'], 'p/c.js': [] }), ['p/a.js', 'p/b.js']);
});

// The real page modules and the real test.
const realModules = () => {
  const list = (dir) => fs.readdirSync(path.join(root, dir), { recursive: true }).map((f) => `${dir}${f.split(path.sep).join('/')}`);
  return mod.moduleImports(mod.pageModules(list), (f) => fs.readFileSync(path.join(root, f), 'utf8'));
};

test('a page module reaches the sections of the modules that import it, at any depth', async (t) => {
  const real = realTest();
  const imports = realModules();
  const cases = [
    ['app/tools/project/levels.js', 'app/tools/architecture/wall.js', 'Drawing and deleting'],
    ['app/tools/architecture/room-bounding.js', 'app/tools/architecture/floor.js', 'Floors, from a boundary'],
    ['app/tools/annotate/detail.js', 'app/tools/annotate/slope.js', 'Floors, sloped and with slab edges'],
  ];
  for (const [file, importer, label] of cases) {
    await t.test(file, () => {
      assert.ok(fs.existsSync(path.join(root, C, file)), `${file} is where this test expects it`);
      assert.ok(mod.importersOf(`${C}${file}`, imports).includes(`${C}${importer}`), `${importer} imports ${file}`);
      const { labels } = plan({ base: real, head: real, changed: [`${C}${file}`], context: { imports } });
      assert.ok(labels.includes(label), `${file} chose ${labels.join('; ')}, not "${label}"`);
    });
  }
  for (const file of ['app/core/viewport3d.js', ...fs.readdirSync(path.join(root, C, 'app/core/view3d'), { recursive: true }).filter((f) => f.endsWith('.js')).map((f) => `app/core/view3d/${f.split(path.sep).join('/')}`)]) {
    await t.test(file, () => {
      const { labels } = plan({ base: real, head: real, changed: [`${C}${file}`], context: { imports } });
      assert.equal(labels.length, mod.read(real).sections.length, `${file} chose ${labels.length} sections, not every one`);
    });
  }
});

// The crates: every crate the server is built from is in the workflow's paths, and a change to one
// runs the sections through the crates built with it.

// The real crates, from SECTIONS_METADATA (the plan job writes it) or from cargo metadata now.
const realCrates = () => {
  let file = process.env.SECTIONS_METADATA;
  if (!file) {
    file = path.join(os.tmpdir(), `sections-metadata-${process.pid}.jsonl`);
    mod.writeMetadata(file);
  }
  return mod.cratesFromMetadata(fs.readFileSync(file, 'utf8').split('\n'));
};

test("every crate the sections' programs are built from is in the workflow's paths, on pull requests and on pushes", () => {
  const text = fs.readFileSync(path.join(root, mod.WORKFLOW), 'utf8');
  const inWorkflow = mod.workflowPaths(text);
  const on = YAML.parse(text).on;
  assert.deepEqual(on.push.paths, on.pull_request.paths, 'a push and a pull request run on the same paths');
  const { dirs, unknown } = mod.builtCrates(realCrates());
  assert.deepEqual(unknown, [], 'every crate built with is in the metadata read');
  assert.ok(dirs.length > 20, `the crates were found (${dirs.length})`);
  const outside = dirs.filter((dir) => !inWorkflow(`${dir}Cargo.toml`) || !inWorkflow(`${dir}src/lib.rs`));
  assert.deepEqual(outside, [], 'crates the server is built from that the workflow does not run for');
});

test('a change to a crate outside the Construct folder that the server is built from runs a section, never none', () => {
  const real = realTest();
  const inWorkflow = mod.workflowPaths(fs.readFileSync(path.join(root, mod.WORKFLOW), 'utf8'));
  const crates = realCrates();
  for (const file of ['projects/engines/crates/engine-text/src/family.rs', 'projects/kit/crates/kit-plugin/src/lib.rs']) {
    const { labels } = plan({ base: real, head: real, changed: [file], context: { crates, inWorkflow } });
    // A223: the sections that name it or a crate depending on it short of the stack, else every one.
    assert.ok(labels.length > 0, `${file} chose no section`);
  }
});

// 7. The states kept: only those a run can start from now (the others are pruned).

test('the state names are those saved after each section but the last', () => {
  const { sections } = mod.read(testText(five));
  assert.deepEqual(mod.stateNames(sections), ['S0', 'S1', 'S2', 'S3'].map(stateName));
});

// A pull request's targeted plan (select.mjs, TARGETED_STACK): the sections chosen, the paths that
// ran none, and the runs as [start, stop].
function targetedPlan({ base, head, changed = [], context = {}, saved = () => true }) {
  const b = base === null ? null : mod.read(base);
  const h = mod.read(head);
  const chosen = mod.choose(b, h, changed, { ...context, targeted: true });
  const labels = [...chosen.keys()].sort((x, y) => x - y).map((i) => h.sections[i].label);
  const runs = mod.jobs(h.sections, chosen.keys(), saved, { targeted: true, links: chosen.links }).map((j) => [j.start, j.stop]);
  return { labels, runs, uncovered: chosen.uncovered };
}
const stackCrates = [
  { name: 'construct-a', dir: `${C}crates/construct-a/`, deps: [] },
  { name: 'construct-b', dir: `${C}crates/construct-b/`, deps: [`${C}crates/construct-a/`] },
  { name: 'construct-api', dir: `${C}crates/construct-api/`, deps: [`${C}crates/construct-a/`, `${C}crates/construct-b/`] },
  { name: 'construct-c', dir: `${C}crates/construct-c/`, deps: [`${C}crates/construct-api/`] },
  { name: 'spare-server', dir: `${C}server/`, deps: [`${C}crates/construct-api/`] },
];

test("targeted, a file in a crate of the stack runs only the sections that name it", () => {
  const t = testText([
    ['S0', 'crates/construct-api/src/cloud/walls.rs'],
    ['S1', 'crates/construct-api/src/cloud/floors.rs'],
    ['S2', 'server/src/fills.rs'],
  ]);
  const changed = [`${C}crates/construct-api/src/cloud/walls.rs`];
  assert.deepEqual(targetedPlan({ base: t, head: t, changed, context: { crates: stackCrates } }).labels, ['S0']);
  // A push the same (A223): a crate is not every section because the server is built from it.
  assert.deepEqual(plan({ base: t, head: t, changed, context: { crates: stackCrates } }).labels, ['S0']);
});

test("targeted, a crate's change reaches the sections of the crates that depend on it, never through the stack's crates", () => {
  const t = testText([
    ['S0', 'crates/construct-b/'],
    ['S1', 'crates/construct-api/src/cloud/x.rs'],
    ['S2', 'crates/construct-c/'],
    ['S3', 'app/tools/c.js'],
  ]);
  const changed = [`${C}crates/construct-a/src/deep.rs`];
  // construct-b depends on construct-a; construct-c depends on it only through construct-api.
  assert.deepEqual(targetedPlan({ base: t, head: t, changed, context: { crates: stackCrates } }).labels, ['S0']);
  // A push the same (A223).
  assert.deepEqual(plan({ base: t, head: t, changed, context: { crates: stackCrates } }).labels, ['S0']);
});

test("a path no Covers line names runs every section, targeted too (never none); the plan's own code none; the test's runners every one", () => {
  const t = testText([
    ['S0', 'app/tools/a.js'],
    ['S1', 'app/tools/b.js'],
  ]);
  assert.deepEqual(targetedPlan({ base: t, head: t, changed: [`${C}app/tools/z.js`] }).labels, ['S0', 'S1']);
  assert.deepEqual(plan({ base: t, head: t, changed: [`${C}app/tools/z.js`] }).labels, ['S0', 'S1']);
  for (const file of [`${C}server/tests/browser/select.mjs`, `${C}server/tests/browser/states.mjs`]) {
    assert.deepEqual(targetedPlan({ base: t, head: t, changed: [file] }).labels, [], file);
  }
  for (const file of [`${C}server/scripts/start-server.sh`, `${C}server/src/seed.rs`, '.github/workflows/construct-server.yml', `${C}server/tests/browser/sections.mjs`]) {
    assert.deepEqual(targetedPlan({ base: t, head: t, changed: [file] }).labels, ['S0', 'S1'], file);
  }
});

test("the stack's own paths run every section, in a push and a pull request alike", () => {
  const t = testText([
    ['S0', 'crates/construct-api/src/cloud/walls.rs'],
    ['S1', 'app/tools/b.js'],
  ]);
  for (const file of [
    `${C}crates/construct-api/src/cloud/tool.rs`,
    `${C}crates/construct-api/src/cloud/commands.rs`,
    `${C}server/src/http.rs`,
    `${C}server/src/main.rs`,
    `${C}app/core/frame.js`,
    'projects/kit/crates/kit-store/src/lib.rs',
  ]) {
    assert.deepEqual(plan({ base: t, head: t, changed: [file], context: { crates: stackCrates } }).labels, ['S0', 'S1'], file);
    assert.deepEqual(targetedPlan({ base: t, head: t, changed: [file], context: { crates: stackCrates } }).labels, ['S0', 'S1'], file);
  }
});

test("a crate that only crates of the stack depend on runs the sections that name it, not every section", () => {
  // construct-regen as it stands: the command layer (construct-api) and the server depend on it.
  const crates = [
    ...stackCrates,
    { name: 'construct-regen', dir: `${C}crates/construct-regen/`, deps: [] },
    { name: 'construct-api', dir: `${C}crates/construct-api/`, deps: [`${C}crates/construct-regen/`] },
  ];
  const t = testText([
    ['S0', 'crates/construct-regen/src/rooms.rs'],
    ['S1', 'crates/construct-api/src/cloud/rooms.rs'],
    ['S2', 'app/tools/b.js'],
  ]);
  const changed = [`${C}crates/construct-regen/src/rooms.rs`];
  assert.deepEqual(plan({ base: t, head: t, changed, context: { crates } }).labels, ['S0']);
  assert.deepEqual(targetedPlan({ base: t, head: t, changed, context: { crates } }).labels, ['S0']);
  // A section that names a file of a crate names the crate: any change to it runs that section.
  assert.deepEqual(plan({ base: t, head: t, changed: [`${C}crates/construct-regen/src/stairs.rs`], context: { crates } }).labels, ['S0']);
  // A crate no section names, that only the stack's crates depend on: every section, never none.
  const unnamed = [...crates, { name: 'construct-z', dir: `${C}crates/construct-z/`, deps: [] }];
  unnamed.find((c) => c.name === 'construct-api' && c.deps.length === 1).deps.push(`${C}crates/construct-z/`);
  assert.deepEqual(plan({ base: t, head: t, changed: [`${C}crates/construct-z/src/lib.rs`], context: { crates: unnamed } }).labels, ['S0', 'S1', 'S2']);
  assert.deepEqual(targetedPlan({ base: t, head: t, changed: [`${C}crates/construct-z/src/lib.rs`], context: { crates: unnamed } }).labels, ['S0', 'S1', 'S2']);
});

test("a tool's own lines in the command layer's list are that tool's change; any other change to the list every section", () => {
  const mod = `${C}crates/construct-api/src/cloud/mod.rs`;
  const tool = (name, guards = '') =>
    `pub const COMMANDS: [&str; 1] = [X];
impl Tool for ${name} {
    const COMMANDS: &'static [&'static str] = &COMMANDS;
${guards}}
`;
  const texts = {
    [`${C}crates/construct-api/src/cloud/trimming.rs`]: tool('TrimTool'),
    [`${C}crates/construct-api/src/cloud/guarded.rs`]: tool('GuardTool', `    const GUARDS: &'static [&'static str] = &["element.delete"];\n`),
  };
  const readText = (f) => texts[f] ?? null;
  const t = testText([
    ['S0', 'crates/construct-api/src/cloud/trimming.rs'],
    ['S1', 'crates/construct-api/src/cloud/guarded.rs'],
    ['S2', 'app/tools/b.js'],
  ]);
  const run = (lines) =>
    plan({ base: t, head: t, changed: [mod], context: { crates: stackCrates, readText, changedLines: (f) => (f === mod ? lines : null) } }).labels;
  // #1638's change: the module and its line in tools!, a tool with no guards.
  assert.deepEqual(run(['pub mod trimming;', '    trimming::TrimTool,']), ['S0']);
  // A tool that guards generic commands: its guard is asked before them in any section.
  assert.deepEqual(run(['pub mod guarded;', '    guarded::GuardTool,']), ['S0', 'S1', 'S2']);
  // Any other line, or lines not known: every section.
  assert.deepEqual(run(['    trimming::TrimTool,', '    elements::ElementTool,', 'use kit_core::Id;']), ['S0', 'S1', 'S2']);
  assert.deepEqual(run(null), ['S0', 'S1', 'S2']);
  // A tool whose module is not there to read: every section.
  assert.deepEqual(run(['pub mod gone;']), ['S0', 'S1', 'S2']);
});

test('targeted, each stretch of chosen sections is a run of its own, stopping at its last section', () => {
  const ten = testText(Array.from({ length: 10 }, (_, i) => [`S${i}`, `app/tools/t${i}.js`]));
  const changed = [2, 3, 7].map((i) => `${C}app/tools/t${i}.js`);
  assert.deepEqual(targetedPlan({ base: ten, head: ten, changed }).runs, [['S2', 'S3'], ['S7', 'S7']]);
  // No state saved before S7: its run starts at the nearest section before it that has one.
  const noS6 = (name) => name !== stateName('S6');
  assert.deepEqual(targetedPlan({ base: ten, head: ten, changed, saved: noS6 }).runs, [['S2', 'S3'], ['S6', 'S7']]);
  // A stretch whose start walks back to where the one before stops runs on from it.
  const near = [2, 4].map((i) => `${C}app/tools/t${i}.js`);
  const noS3 = (name) => name !== stateName('S3');
  assert.deepEqual(targetedPlan({ base: ten, head: ten, changed: near, saved: noS3 }).runs, [['S2', 'S4']]);
  // The first section starts on the seed.
  const first = mod.jobs(mod.read(ten).sections, [0], () => true, { targeted: true });
  assert.equal(first[0].state, null);
  assert.equal(first[0].sections, 1);
});

test('targeted, past MAX_RUNS stretches the two with the fewest sections between them are joined', () => {
  const n = 2 * (mod.MAX_RUNS + 1) + 1;
  const t = testText(Array.from({ length: n }, (_, i) => [`S${i}`, `app/tools/t${i}.js`]));
  // Every other section, MAX_RUNS + 1 stretches; the gap after the last but one is the narrowest.
  const picked = Array.from({ length: mod.MAX_RUNS + 1 }, (_, k) => 2 * k);
  picked[picked.length - 1] -= 1;
  const runs = targetedPlan({ base: t, head: t, changed: picked.map((i) => `${C}app/tools/t${i}.js`) }).runs;
  assert.equal(runs.length, mod.MAX_RUNS);
  const last = picked.at(-1);
  assert.deepEqual(runs.at(-1), [`S${picked.at(-2)}`, `S${last}`]);
  assert.deepEqual(runs[0], ['S0', 'S0']);
});

test('targeted, a section that uses a name a section before it declares anew runs in one stretch with it', () => {
  const at = (value) =>
    testText([
      ['S0', 'app/tools/t0.js'],
      ['S1', 'app/tools/t1.js', `const shared = ${value};`],
      ['S2', 'app/tools/t2.js'],
      ['S3', 'app/tools/t3.js'],
      ['S4', 'app/tools/t4.js', 'check(shared);'],
      ['S5', 'app/tools/t5.js'],
    ]);
  const { labels, runs } = targetedPlan({ base: at(1), head: at(2) });
  assert.deepEqual(labels, ['S1', 'S4']);
  assert.deepEqual(runs, [['S1', 'S4']]);
});
