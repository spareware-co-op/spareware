// The saved states of the two-browser test's sections, for the workflow (construct-server.yml): which
// saved states a run starts from (scripts/browser-sections-plan.sh), and which states a run that
// saves hands on (the job `sections`).
//
//   node states.mjs --choose --engine <engine> --repo <owner/name> --lands-on <branch> [--run <id>]
//     prints "<run> <commit>": the run whose artifact browser-states-<engine> the engine's run starts
//     from and the commit it was made at, or "none"
//   node states.mjs --keep --states <folder> --started <file> [--state <name>] [--targeted [--failed-from <label>]]
//     leaves in the folder only the states to hand on (keepStates), and says what it left out
//
// A failed call to GitHub or git fails it: the plan never runs from the seed for want of an answer.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { stateName } from './sections.mjs';
import { read, stateNames, testText, WORKFLOW } from './select.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../../..');

// The saved states a run starts from: of this engine's artifacts browser-states-<engine>, those made
// on the branch the change lands on (`landsOn`), at a commit in the tested commit's history
// (`isAncestor`), and not by this run itself (`runId`: a run re-run whole measures its change again,
// rather than from what an earlier try of it kept); of those, the ones at the commit nearest the
// tested one (`distance`, the commits between; a run re-run later saves later than a newer commit's),
// the newest first at one commit; and of those, the first made by this workflow on a push or by hand,
// in this repository. Returns { run, commit } or null. `gh(endpoint)` answers a GitHub API call (it
// throws when the call fails, and so does this); `say` is told why a run's states were not taken.
export function chooseStates({ engine, repo, landsOn, runId, gh, isAncestor, distance, say = () => {} }) {
  const name = `browser-states-${engine}`;
  const { artifacts } = gh(`repos/${repo}/actions/artifacts?name=${name}&per_page=100`);
  if (!Array.isArray(artifacts)) throw new Error(`FAILED: GitHub gave no list of the artifacts ${name}`);
  const newest = [...artifacts].sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)));
  const near = [];
  newest.forEach((artifact, order) => {
    const made = artifact.workflow_run ?? {};
    if (artifact.name !== name || artifact.expired || !made.id || !made.head_sha) return;
    if (String(made.id) === String(runId ?? '') || made.head_branch !== landsOn) return;
    if (!isAncestor(made.head_sha)) return;
    near.push({ run: made.id, commit: made.head_sha, steps: distance(made.head_sha), order });
  });
  near.sort((a, b) => a.steps - b.steps || a.order - b.order);
  for (const found of near) {
    const run = gh(`repos/${repo}/actions/runs/${found.run}`);
    const by = `${run.path} ${run.event} ${run.head_repository?.full_name}`;
    if (run.path === WORKFLOW && ['push', 'workflow_dispatch'].includes(run.event) && run.head_repository?.full_name === repo) {
      return { run: found.run, commit: found.commit };
    }
    say(`Not taken: the states of run ${found.run} (${by}).`);
  }
  return null;
}

// What a run that saves hands on, in `folder` (each state a folder named after it, its meta.json
// written last): the states before its start (`state`, the one it started on, and those before it
// among `names`, the states the test can start from now, in order), and the states it saved itself
// (a meta.json newer than `started`, a file touched just before the test began). Every other state
// is removed: on a red, those from the section it failed in on, which were saved at an older commit;
// a state the run began but did not finish; the state after the last section; and those of
// sections no longer in the test. Returns { kept, left } (names), in `names` order for kept.
//
// Targeted (`targeted`, select.mjs's TARGETED_STACK), the run went over stretches of the test, so
// every state it started with is still the latest of its section: each complete state of a section
// still in the test is kept, less those from the section a stretch failed in on (`failedFrom`, the
// label of that stretch's first section), so a later run starts there or before and runs it again.
export function keepStates({ folder, names, state, started, targeted = false, failedFrom = null }) {
  if (targeted) return keepTargeted({ folder, names, failedFrom });
  const before = state && names.includes(state) ? names.slice(0, names.indexOf(state) + 1) : [];
  const startedAt = started && fs.existsSync(started) ? fs.statSync(started).mtimeMs : null;
  const kept = [];
  const left = [];
  for (const name of fs.readdirSync(folder).sort()) {
    const at = path.join(folder, name);
    const meta = path.join(at, 'meta.json');
    const fresh = startedAt !== null && fs.existsSync(meta) && fs.statSync(meta).mtimeMs > startedAt;
    if (names.includes(name) && fs.statSync(at).isDirectory() && (before.includes(name) || fresh)) kept.push(name);
    else {
      left.push(name);
      fs.rmSync(at, { recursive: true, force: true });
    }
  }
  kept.sort((a, b) => names.indexOf(a) - names.indexOf(b));
  return { kept, left };
}

function keepTargeted({ folder, names, failedFrom }) {
  const cut = failedFrom === null ? names.length : names.indexOf(stateName(failedFrom));
  const upTo = cut < 0 ? names.length : cut;
  const kept = [];
  const left = [];
  for (const name of fs.readdirSync(folder).sort()) {
    const at = path.join(folder, name);
    const index = names.indexOf(name);
    if (index >= 0 && index < upTo && fs.statSync(at).isDirectory() && fs.existsSync(path.join(at, 'meta.json'))) kept.push(name);
    else {
      left.push(name);
      fs.rmSync(at, { recursive: true, force: true });
    }
  }
  kept.sort((a, b) => names.indexOf(a) - names.indexOf(b));
  return { kept, left };
}

const git = (args) => spawnSync('git', args, { cwd: root, encoding: 'utf8' });

// The command line, as a function the tests can call with made-up answers (`deps`); returns the exit code.
export function cli(argv, deps = {}) {
  const arg = (name) => {
    const at = argv.indexOf(name);
    return at >= 0 ? argv[at + 1] : undefined;
  };
  const gh =
    deps.gh ??
    ((endpoint) => JSON.parse(execFileSync('gh', ['api', endpoint], { encoding: 'utf8', maxBuffer: 64 << 20 })));
  const print = deps.print ?? ((line) => console.log(line));
  const warn = deps.warn ?? ((line) => console.error(line));
  try {
    if (argv.includes('--choose')) {
      const head = deps.head ?? git(['rev-parse', 'HEAD']).stdout.trim();
      const isAncestor =
        deps.isAncestor ??
        ((sha) => {
          const r = git(['merge-base', '--is-ancestor', sha, head]);
          // 1: not an ancestor; 128: a commit this history does not hold, so not one either.
          if (r.status === 0) return true;
          if (r.status === 1 || r.status === 128) return false;
          throw new Error(`FAILED: git merge-base --is-ancestor ${sha} ${head}: ${r.stderr}`);
        });
      const distance =
        deps.distance ??
        ((sha) => {
          const r = git(['rev-list', '--count', `${sha}..${head}`]);
          if (r.status !== 0) throw new Error(`FAILED: git rev-list --count ${sha}..${head}: ${r.stderr}`);
          return Number(r.stdout.trim());
        });
      const engine = arg('--engine');
      const repo = arg('--repo');
      const landsOn = arg('--lands-on');
      if (!engine || !repo || !landsOn) throw new Error('usage: node states.mjs --choose --engine <engine> --repo <owner/name> --lands-on <branch> [--run <id>]');
      const found = chooseStates({ engine, repo, landsOn, runId: arg('--run'), gh, isAncestor, distance, say: warn });
      print(found ? `${found.run} ${found.commit}` : 'none');
      return 0;
    }
    if (argv.includes('--keep')) {
      const folder = arg('--states');
      if (!folder) throw new Error('usage: node states.mjs --keep --states <folder> --started <file> [--state <name>] [--targeted [--failed-from <label>]]');
      const names = deps.names ?? stateNames(read(testText()).sections);
      const targeted = argv.includes('--targeted');
      const failedFrom = arg('--failed-from') || null;
      const { kept, left } = keepStates({ folder, names, state: arg('--state') || null, started: arg('--started'), targeted, failedFrom });
      for (const name of left) print(`left out: ${name}`);
      print(`${kept.length} of ${names.length} states kept`);
      return 0;
    }
    throw new Error('usage: node states.mjs --choose ... | --keep ...');
  } catch (error) {
    warn(error.message);
    return 1;
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = cli(process.argv.slice(2));
}
