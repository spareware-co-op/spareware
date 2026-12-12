// The tests of the saved states' rules: which a run may start from (sections.mjs's stateRefusal),
// which the plan takes from GitHub (states.mjs's chooseStates, on made-up answers: no test calls
// GitHub), which a run that saves hands on (states.mjs's keepStates, on made-up folders), and what a
// section's end keeps of the pages (sections.mjs's runSections, on a made-up test).
// `node --test states.test.mjs`; the workflow's plan job runs them before it plans.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { stateName, stateRefusal } from './sections.mjs';
import { chooseStates, cli, keepStates } from './states.mjs';

// 4. A carried state is taken only when the plan measured from the commit it was saved at.

const meta = { label: 'S1', testHash: 'h1', code: 'c0ffee default' };
const want = { label: 'S1', testHash: 'h1', code: 'abc123 default', carried: true, planBase: 'aaaa', statesCommit: 'aaaa' };

test('a carried state is taken when the plan measured from its commit, on the same engine and test', () => {
  assert.equal(stateRefusal(meta, want), null);
});

test("a carried state is refused when the plan's base is not the commit the states were saved at", () => {
  assert.match(stateRefusal(meta, { ...want, planBase: 'bbbb' }), /did not measure the change from the commit the states were saved at \(bbbb against aaaa\)/);
  assert.match(stateRefusal(meta, { ...want, statesCommit: undefined }), /did not measure the change/);
  assert.match(stateRefusal(meta, { ...want, planBase: undefined, statesCommit: undefined }), /did not measure the change/);
});

test('a carried state is refused on another engine, after another section, or from other test text', () => {
  assert.match(stateRefusal(meta, { ...want, code: 'abc123 kernel' }), /another engine/);
  assert.match(stateRefusal(meta, { ...want, label: 'S2' }), /saved after "S1"/);
  assert.match(stateRefusal(meta, { ...want, testHash: 'h2' }), /test up to and including that section has changed/);
});

test('without carried states, a state from other code is refused, as when run by hand', () => {
  assert.match(stateRefusal(meta, { ...want, carried: false }), /saved from other code/);
  assert.equal(stateRefusal(meta, { ...want, carried: false, code: meta.code }), null);
});

// 5 to 7. The states the plan takes: this workflow's push or hand runs, on the branch the change
// lands on, in this repository, at an ancestor, nearest first, never the run's own.

const REPO = 'co-op/repo';
const WORKFLOW = '.github/workflows/construct-server.yml';
// A made-up GitHub: artifacts as [run, commit, branch, created, extra], runs by id.
function github(artifacts, runs) {
  const calls = [];
  const gh = (endpoint) => {
    calls.push(endpoint);
    if (endpoint.startsWith(`repos/${REPO}/actions/artifacts?name=browser-states-default`)) {
      return {
        artifacts: artifacts.map(([run, sha, branch, created, extra = {}]) => ({
          name: 'browser-states-default',
          expired: false,
          created_at: created,
          workflow_run: { id: run, head_sha: sha, head_branch: branch },
          ...extra,
        })),
      };
    }
    const id = Number(endpoint.split('/').at(-1));
    if (runs[id]) return runs[id];
    throw new Error(`unexpected call: ${endpoint}`);
  };
  return { gh, calls };
}
const made = (event, extra = {}) => ({ path: WORKFLOW, event, head_repository: { full_name: REPO }, ...extra });
// Commits: how many commits each is behind the one tested, or absent when not in its history.
const history = { c1: 1, c2: 2, c3: 3, c4: 4, c5: 5 };
const choose = (gh, extra = {}) =>
  chooseStates({
    engine: 'default',
    repo: REPO,
    landsOn: 'main',
    runId: '900',
    gh,
    isAncestor: (sha) => sha in history,
    distance: (sha) => history[sha],
    ...extra,
  });

test("the plan takes only this workflow's push or hand runs on the branch, in this repository, at an ancestor, nearest first", () => {
  const { gh } = github(
    [
      [101, 'c1', 'main', '2026-12-02T09:00:00Z'], // nearest, but a pull request's run
      [102, 'c1', 'main', '2026-12-02T08:00:00Z'], // nearest, another workflow's
      [103, 'c2', 'main', '2026-12-02T07:00:00Z'], // a fork's
      [104, 'cX', 'main', '2026-12-02T10:00:00Z'], // not in the tested commit's history
      [105, 'c1', 'other', '2026-12-02T10:00:00Z'], // another branch
      [106, 'c1', 'main', '2026-12-02T11:00:00Z', { expired: true }], // expired
      [107, 'c4', 'main', '2026-12-02T12:00:00Z'], // the newest of all, but further back
      [108, 'c3', 'main', '2026-12-01T00:00:00Z'], // the oldest, but the nearest taken
    ],
    {
      101: made('pull_request'),
      102: made('push', { path: '.github/workflows/other.yml' }),
      103: made('push', { head_repository: { full_name: 'fork/repo' } }),
      107: made('push'),
      108: made('workflow_dispatch'),
    },
  );
  assert.deepEqual(choose(gh), { run: 108, commit: 'c3' });
});

test("the plan never takes the run's own states", () => {
  const { gh, calls } = github([[900, 'c1', 'main', '2026-12-02T09:00:00Z']], { 900: made('push') });
  assert.equal(choose(gh), null);
  assert.ok(!calls.some((c) => c.endsWith('/runs/900')), 'its own run is not even asked about');
});

test('the plan takes the newest of the states saved at one commit', () => {
  const { gh } = github(
    [
      [201, 'c2', 'main', '2026-12-02T08:00:00Z'],
      [202, 'c2', 'main', '2026-12-02T09:00:00Z'],
    ],
    { 201: made('push'), 202: made('push') },
  );
  assert.deepEqual(choose(gh), { run: 202, commit: 'c2' });
});

test('with no states saved, the plan takes none', () => {
  const { gh } = github([], {});
  assert.equal(choose(gh), null);
});

test('a failed call to GitHub fails the plan, never a run from the seed', () => {
  const down = () => {
    throw new Error('HTTP 502: Bad Gateway');
  };
  assert.throws(() => choose(down), /HTTP 502/);
  const { gh } = github([[301, 'c1', 'main', '2026-12-02T08:00:00Z']], {});
  assert.throws(() => choose(gh), /unexpected call/, 'a run that cannot be asked about fails it too');
  const out = [];
  const code = cli(['--choose', '--engine', 'default', '--repo', REPO, '--lands-on', 'main'], {
    gh: down,
    head: 'h',
    isAncestor: () => true,
    distance: () => 0,
    print: (l) => out.push(l),
    warn: (l) => out.push(l),
  });
  assert.equal(code, 1, 'the command fails, so the plan script stops');
  assert.ok(!out.includes('none'), 'and it never says "none"');
});

// 7. What a run that saves hands on: the states before its start and those it saved, no others.

function folder(states) {
  const at = fs.mkdtempSync(path.join(os.tmpdir(), 'states-'));
  for (const [name, when, whole = true] of states) {
    fs.mkdirSync(path.join(at, name, 'backup'), { recursive: true });
    if (whole) {
      const file = path.join(at, name, 'meta.json');
      fs.writeFileSync(file, '{}');
      fs.utimesSync(file, when, when);
    }
  }
  return at;
}
const names = ['s0', 's1', 's2', 's3', 's4', 's5'];
const OLD = new Date('2026-12-01T00:00:00Z');
const NEW = new Date('2026-12-02T12:00:00Z');
const started = (at) => {
  const file = path.join(at, '..', `${path.basename(at)}.started`);
  fs.writeFileSync(file, '');
  fs.utimesSync(file, new Date('2026-12-02T00:00:00Z'), new Date('2026-12-02T00:00:00Z'));
  return file;
};

test('a red run from a saved state keeps the states before the section it failed in, and no others', () => {
  // Started on s1 (after section 1); sections 2 and 3 passed and saved; section 4 failed mid-save.
  const at = folder([...names.map((n) => [n, OLD]), ['s2', NEW], ['s3', NEW], ['s-removed', OLD], ['s-last', NEW]]);
  fs.rmSync(path.join(at, 's4', 'meta.json'));
  const { kept, left } = keepStates({ folder: at, names, state: 's1', started: started(at) });
  assert.deepEqual(kept, ['s0', 's1', 's2', 's3']);
  assert.deepEqual(left.sort(), ['s-last', 's-removed', 's4', 's5']);
  assert.deepEqual(fs.readdirSync(at).sort(), ['s0', 's1', 's2', 's3']);
});

test('a red run from the seed keeps only the states it saved', () => {
  const at = folder([
    ['s0', NEW],
    ['s1', NEW],
    ['s2', OLD, false],
  ]);
  assert.deepEqual(keepStates({ folder: at, names, state: null, started: started(at) }).kept, ['s0', 's1']);
});

test('a run that passed hands on every state the test can start from', () => {
  const at = folder([...names.map((n, i) => [n, i < 2 ? OLD : NEW]), ['s-last', NEW]]);
  assert.deepEqual(keepStates({ folder: at, names, state: 's1', started: started(at) }).kept, names);
});

test('a run that never began keeps only the states before its start', () => {
  const at = folder(names.map((n) => [n, OLD]));
  assert.deepEqual(keepStates({ folder: at, names, state: 's2', started: path.join(at, 'never') }).kept, ['s0', 's1', 's2']);
});

// 8. The end of each section keeps the view each signed-in page shows. A run started after the
// section that signs someone in, whose page no section it runs uses, never opens that page: the end
// leaves it out (it threw there in run 46889146491). SECTIONS_UNDER_TEST=<path> runs this against
// another copy of sections.mjs.

const ENV = {
  SAVE_SECTIONS: '1',
  SECTION_CODE: 'abc123 default',
  START_AT: '',
  ONLY: '',
  STOP_AT: '',
  SECTIONS_PLAN: '',
  SECTION_STATES_CARRIED: '',
  SECTIONS_RESTORED: '',
};

// A made-up test, laid out as the real one is (parts.mjs) in a new folder: the first section signs
// `viewer` in; the second never names that page. `more` is what a test changes: `helpers` (its text),
// `second` (the second section's text). Returns the folder, a way to run it, and where states are.
function madeUpTest(more = {}) {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const sections = pathToFileURL(path.resolve(here, process.env.SECTIONS_UNDER_TEST ?? './sections.mjs')).href;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sections-end-'));
  const madeUp = path.join(dir, 'made_up.mjs');
  fs.writeFileSync(madeUp, `await (await import(${JSON.stringify(sections)})).runSections(${JSON.stringify(dir)});\nprocess.exit(0);\n`);
  const write = (name, text) => fs.writeFileSync(path.join(dir, name), text);
  write(
    'helpers.mjs',
    more.helpers ??
      [
        "const signIn = async (who) => ({ who, isClosed: () => false, evaluate: async () => ({ openView: null, screen: 'plan', view: 'l1' }) });",
        "const browser = { close: async () => console.log('THE BROWSER CLOSED') };",
        'export { signIn, browser };',
        '',
      ].join('\n'),
  );
  fs.mkdirSync(path.join(dir, 'sections'));
  write(
    'sections/0010-sign-one-person-in.mjs',
    ["console.log('\\nSign one person in');", "const viewer = await signIn('viewer');", 'const count = 1;', ''].join('\n'),
  );
  write('sections/0020-a-later-section.mjs', more.second ?? ["console.log('\\nA later section');", 'const total = count + 1;', ''].join('\n'));
  const states = path.join(dir, 'states');
  const run = (extra) =>
    spawnSync(process.execPath, [madeUp], {
      encoding: 'utf8',
      env: { ...process.env, ...ENV, SECTION_STATES: states, STACK_SAVE: `"${process.execPath}" -e 0`, ...extra },
    });
  const pagesOf = (label) => JSON.parse(fs.readFileSync(path.join(states, stateName(label), 'pages.json'), 'utf8'));
  return { dir, write, run, pagesOf, states };
}

test('a section ends, and keeps its state, without a page the started run never opened', () => {
  const t = madeUpTest();
  try {
    // The whole test saves the state after each section, the viewer's view with it.
    const whole = t.run({});
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    assert.deepEqual(t.pagesOf('Sign one person in'), { viewer: { openView: null, screen: 'plan', view: 'l1' } });
    // Started at the later section, it never signs the viewer in, and still saves its state.
    const later = t.run({ START_AT: 'A later section', SECTIONS_RESTORED: '1' });
    assert.equal(later.status, 0, `${later.stdout}${later.stderr}`);
    assert.deepEqual(t.pagesOf('A later section'), {});
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
});

test('a page the started run uses only through a function of a section before the start is signed in', () => {
  // Run 48956149065: a stretch from "Levels, on the page" used Anna's page only through asAnna, a
  // function of the section before it, and Anna was never signed in. The first section here keeps a
  // function that names the viewer through another; the later section names only the outer one.
  const t = madeUpTest({
    // A page that shows no level's plan, so bringing it back clicks nothing.
    helpers: [
      "const signIn = async (who) => ({ who, isClosed: () => false, evaluate: async () => ({ openView: null, screen: 'plan', view: 'none' }) });",
      "const browser = { close: async () => console.log('THE BROWSER CLOSED') };",
      'export { signIn, browser };',
      '',
    ].join('\n'),
    second: ["console.log('\\nA later section');", 'const shown = await looks();', "if (!shown?.who) throw new Error('nobody is signed in');", ''].join('\n'),
  });
  try {
    t.write(
      'sections/0010-sign-one-person-in.mjs',
      [
        "console.log('\\nSign one person in');",
        "const viewer = await signIn('viewer');",
        'const count = 1;',
        'function page() { return viewer; }',
        'const looks = async () => page();',
        '',
      ].join('\n'),
    );
    const whole = t.run({});
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    const later = t.run({ START_AT: 'A later section', SECTIONS_RESTORED: '1' });
    assert.equal(later.status, 0, `${later.stdout}${later.stderr}`);
    assert.deepEqual(t.pagesOf('A later section'), { viewer: { openView: null, screen: 'plan', view: 'none' } });
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
});

// 9. A saved state is stamped with helpers.mjs too: the sections import only its names, so an edit
// to a helper changes none of their text, yet changes what every section does.

test('a state saved before an edit to helpers.mjs is refused, with or without carried states', () => {
  const t = madeUpTest();
  try {
    const whole = t.run({});
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    const start = { START_AT: 'A later section', SECTIONS_RESTORED: '1' };
    assert.equal(t.run(start).status, 0, 'the same helpers: the state is taken');
    const edited = fs.readFileSync(path.join(t.dir, 'helpers.mjs'), 'utf8').replace("view: 'l1'", "view: 'l2'");
    t.write('helpers.mjs', edited);
    for (const more of [{}, { SECTION_STATES_CARRIED: '1', PLAN_BASE: 'abc123', STATES_COMMIT: 'abc123' }]) {
      const again = t.run({ ...start, ...more });
      assert.notEqual(again.status, 0, 'the edited helpers: the state is refused');
      assert.match(`${again.stdout}${again.stderr}`, /the test up to and including that section has changed/);
    }
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
});

// 9b. A targeted run on a push (SECTION_STATES_TARGETED, SAVE_SECTIONS) runs its stretches one after
// another on one folder of states. A stretch that starts on the seed must not throw away the states
// the later stretches start on: main's run 47810105465 failed so, its first stretch (from "Before
// signing in") emptying the folder before the second asked for the state after "Formulas, on the page".

test('a targeted stretch from the seed keeps the states the later stretches start on', () => {
  const t = madeUpTest();
  try {
    t.write('sections/0030-the-last-section.mjs', ["console.log('\\nThe last section');", 'const last = 3;', ''].join('\n'));
    const whole = t.run({});
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    const targeted = { SECTION_STATES_TARGETED: '1' };
    const first = t.run({ ...targeted, START_AT: 'Sign one person in', STOP_AT: 'Sign one person in' });
    assert.equal(first.status, 0, `${first.stdout}${first.stderr}`);
    assert.ok(fs.existsSync(path.join(t.states, stateName('A later section'), 'meta.json')), 'the state after the second section is still there');
    const second = t.run({ ...targeted, START_AT: 'The last section', SECTIONS_RESTORED: '1' });
    assert.equal(second.status, 0, `the later stretch starts on it: ${second.stdout}${second.stderr}`);
    // A whole run from the seed (not targeted) still makes every state anew.
    const fresh = t.run({ START_AT: 'Sign one person in', STOP_AT: 'Sign one person in' });
    assert.equal(fresh.status, 0, `${fresh.stdout}${fresh.stderr}`);
    assert.ok(!fs.existsSync(path.join(t.states, stateName('A later section'))), 'a run that is not targeted clears the old states');
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
});

// 10. The module a run writes beside the test is never left behind: a page error in signIn ends the
// process with process.exit(1), which skips cleanup after the run.

test('the module a run writes is removed on every way out, and git ignores it', () => {
  const t = madeUpTest({ second: ["console.log('\\nA later section');", 'process.exit(1);', ''].join('\n') });
  try {
    const failed = t.run({ SAVE_SECTIONS: '' });
    assert.equal(failed.status, 1, `${failed.stdout}${failed.stderr}`);
    assert.deepEqual(fs.readdirSync(t.dir).filter((n) => n.endsWith('.sections.mjs')), [], 'no module is left after process.exit(1)');
    const passed = madeUpTest();
    try {
      const ok = passed.run({ SAVE_SECTIONS: '' });
      assert.equal(ok.status, 0, `${ok.stdout}${ok.stderr}`);
      assert.deepEqual(fs.readdirSync(passed.dir).filter((n) => n.endsWith('.sections.mjs')), [], 'nor after a run that passes');
    } finally {
      fs.rmSync(passed.dir, { recursive: true, force: true });
    }
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
  const here = path.dirname(fileURLToPath(import.meta.url));
  const ignored = spawnSync('git', ['check-ignore', '-q', path.join(here, 'two_browsers.sections.mjs')], { cwd: here });
  assert.equal(ignored.status, 0, 'git ignores two_browsers.sections.mjs');
});

// 11. The closing line comes after the browser is closed, and the last section's state is saved
// while the pages are still open.

test('the browser is closed before the closing line, and after the last section saved its state', () => {
  const t = madeUpTest();
  try {
    const whole = t.run({});
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    const out = whole.stdout;
    assert.ok(out.indexOf('THE BROWSER CLOSED') >= 0, out);
    assert.ok(out.indexOf('THE BROWSER CLOSED') < out.indexOf('The browser checks passed'), 'closed first, then the closing line');
    assert.ok(out.indexOf('section "A later section" took') < out.indexOf('THE BROWSER CLOSED'), "the last section's end comes before the close");
  } finally {
    fs.rmSync(t.dir, { recursive: true, force: true });
  }
});

// 9. A targeted run (select.mjs's TARGETED_STACK) starts stretches on main's states though a section
// before them changed, and hands on every complete state it holds, less those from a red stretch on.

test('a targeted carried state is taken though the test before it changed; never after another section or on another engine', () => {
  const targeted = { ...want, targeted: true };
  assert.equal(stateRefusal(meta, { ...targeted, testHash: 'h2' }), null);
  assert.match(stateRefusal(meta, { ...targeted, label: 'S2' }), /saved after "S1"/);
  assert.match(stateRefusal(meta, { ...targeted, code: 'abc123 kernel' }), /another engine/);
  assert.match(stateRefusal(meta, { ...targeted, planBase: 'bbbb' }), /did not measure the change/);
  // Targeted alone, without carried states, is no reason to take one from other code.
  assert.match(stateRefusal(meta, { ...targeted, carried: false, testHash: 'h2' }), /saved from other code/);
});

const labels = ['L0', 'L1', 'L2', 'L3', 'L4', 'L5'];
const named = labels.map((l) => stateName(l));

test('a targeted run that passed hands on every complete state of a section still in the test', () => {
  const at = folder([...named.map((n, i) => [n, i % 2 ? OLD : NEW]), ['s-removed', OLD]]);
  fs.rmSync(path.join(at, named[5], 'meta.json'));
  const { kept, left } = keepStates({ folder: at, names: named, targeted: true });
  assert.deepEqual(kept, named.slice(0, 5));
  assert.deepEqual(left.sort(), [named[5], 's-removed'].sort());
});

test('a targeted run with a red stretch leaves out the states from that stretch on', () => {
  const at = folder(named.map((n) => [n, OLD]));
  const { kept } = keepStates({ folder: at, names: named, targeted: true, failedFrom: 'L3' });
  // The state after L2 (the one the red stretch started on) stays, so a later run starts there.
  assert.deepEqual(kept, named.slice(0, 3));
  assert.deepEqual(fs.readdirSync(at).sort(), named.slice(0, 3).sort());
  // A red stretch at the first section leaves none.
  const all = folder(named.map((n) => [n, OLD]));
  assert.deepEqual(keepStates({ folder: all, names: named, targeted: true, failedFrom: 'L0' }).kept, []);
});

test('the keep command takes --targeted and --failed-from', () => {
  const at = folder(named.map((n) => [n, OLD]));
  const lines = [];
  assert.equal(cli(['--keep', '--states', at, '--started', path.join(at, 'never'), '--targeted', '--failed-from', 'L4'], { names: named, print: (l) => lines.push(l) }), 0);
  assert.deepEqual(fs.readdirSync(at).sort(), named.slice(0, 4).sort());
  assert.equal(lines.at(-1), `4 of ${named.length} states kept`);
  const none = folder(named.map((n) => [n, OLD]));
  assert.equal(cli(['--keep', '--states', none, '--started', path.join(none, 'never'), '--targeted', '--failed-from', ''], { names: named, print: () => {} }), 0);
  assert.equal(fs.readdirSync(none).length, named.length);
});
