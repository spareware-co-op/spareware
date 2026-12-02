// Which sections of the two-browser test a change runs, and in which jobs, for the workflow
// (construct-server.yml's job `sections-plan`).
//
//   node select.mjs --base <commit> --changed <file> [--states <folder>] [--every]
//     --base     the commit the change is measured from: where a pull request left main, or on main
//                the commit whose saved states the run starts from
//     --changed  a file of the paths the change touches, from the repository's root, one a line
//     --states   the folder of saved states the jobs start from (sections.mjs names them)
//     --every    every section, in one run from the seed (the states made anew)
// It prints the jobs as JSON, [{ start, stop, sections }], each a run from the section `start`
// through the section `stop` (START_AT and STOP_AT), and on stderr why each section was chosen.
//
// A section is chosen when the change
//   - changes its own text in two_browsers.mjs (from its heading to the next), or a top-level name
//     it uses that another section declares (a helper written in an earlier section), or
//   - touches a path its "// Covers:" lines name (two_browsers.mjs says how), or
//   - touches the stack, STACK below, which every section runs on: the test's prelude (its text
//     before the first section) and its runners, the scripts and settings that start the server, the
//     workflow, and the server's and the page's core. A change to the stack chooses every section.
// A change that touches none of these chooses no section, and no browser runs.
//
// A chosen section runs alone (START_AT and ONLY) on the state saved after the section before it.
// When that state is not among the saved ones (a section added before it, or no states saved yet)
// its job starts at the nearest section before it whose state before it is saved, or at the first
// section, on the seed, and runs through it.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'acorn';
import { heading, stateName } from './sections.mjs';

const CONSTRUCT = 'projects/spare-construct/';
const TEST = `${CONSTRUCT}server/tests/browser/two_browsers.mjs`;
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');

// Every section runs on these. Paths as a Covers line writes them (from projects/spare-construct/; a
// leading '/' is from the repository's root; a trailing '/' is a folder).
export const STACK = [
  // the test's runners and packages (its prelude is read from the test itself)
  'server/tests/browser/sections.mjs',
  'server/tests/browser/select.mjs',
  'server/tests/browser/package.json',
  'server/tests/browser/package-lock.json',
  // what starts the stack for it, and the workflow that runs it
  'server/scripts/',
  'server/config/',
  '/.github/workflows/construct-server.yml',
  // the server, one program every section talks to (the parts only some sections use: SERVER_OWN)
  'server/src/',
  'server/Cargo.toml',
  'server/Cargo.lock',
  'server/shapes-kernel/',
  // the page's frame and core, and the ribbon, libraries and shapes package every page loads
  'app/head.html',
  'app/body.html',
  'app/connect.js',
  'app/connect.css',
  'demo/index.html',
  'app/core/',
  'app/tools/index.js',
  'app/pkg/',
  '/design/ribbon/',
  '/design/vendor/',
  // the records every edit writes and reads, the edit path, the regeneration every element passes
  // through, the shapes built from it, and the store under them
  'crates/construct-model/',
  'crates/construct-elements/',
  'crates/construct-categories/',
  'crates/construct-params/',
  'crates/construct-types/',
  'crates/construct-transport/',
  'crates/construct-shapes/',
  'crates/construct-wasm/',
  'crates/construct-api/Cargo.toml',
  'crates/construct-api/src/lib.rs',
  'crates/construct-api/src/error.rs',
  'crates/construct-api/src/schema.rs',
  'crates/construct-api/src/transport/',
  'crates/construct-api/src/cloud/mod.rs',
  'crates/construct-api/src/cloud/commands.rs',
  'crates/construct-api/src/cloud/transaction.rs',
  'crates/construct-api/src/cloud/elements.rs',
  'crates/construct-api/src/cloud/tool.rs',
  'crates/construct-api/src/cloud/access.rs',
  'crates/construct-api/src/cloud/undo.rs',
  'crates/construct-api/src/cloud/loading.rs',
  'crates/construct-api/src/cloud/directory.rs',
  'crates/construct-regen/Cargo.toml',
  'crates/construct-regen/src/lib.rs',
  'crates/construct-regen/src/regenerator.rs',
  'crates/construct-regen/src/read_memo.rs',
  'crates/construct-regen/src/display_index.rs',
  'crates/construct-regen/src/flat.rs',
  'crates/construct-regen/src/turns.rs',
  'crates/construct-regen/src/stand_in.rs',
  'crates/construct-regen/src/kernel.rs',
  'crates/construct-regen/src/kernel/',
  '/projects/engines/',
  '/projects/kit/crates/kit-core/',
  '/projects/kit/crates/kit-ops/',
  '/projects/kit/crates/kit-store/',
  '/projects/kit/crates/kit-sync/',
  '/projects/kit/services/store/',
  '/projects/kit/services/accounts/',
  '/projects/kit/services/Cargo.toml',
  '/projects/kit/services/Cargo.lock',
  '/Cargo.lock',
];
// Parts of the server and the page's core that only some sections use: those name them in their
// Covers lines, and a change to them is not a change to the stack.
export const SERVER_OWN = [
  'server/src/plan.rs',
  'server/src/section.rs',
  'server/src/fills.rs',
  'server/src/fonts.rs',
  'server/src/report.rs',
  'server/src/replay.rs',
  'server/src/ifc_export.rs',
  'server/src/scene_cells.rs',
  'server/src/scene_display.rs',
  'server/src/scene_displays.rs',
  'server/src/scene_occupied.rs',
  'app/core/view3d/',
  'app/core/viewport3d.js',
];

const fromRoot = (p) => (p.startsWith('/') ? p.slice(1) : `${CONSTRUCT}${p}`);
const touches = (changed, p) => {
  const at = fromRoot(p);
  return at.endsWith('/') ? changed.startsWith(at) : changed === at;
};

function names(pattern, into = []) {
  if (!pattern) return into;
  if (pattern.type === 'Identifier') into.push(pattern.name);
  else if (pattern.type === 'ObjectPattern') for (const p of pattern.properties) names(p.value ?? p.argument, into);
  else if (pattern.type === 'ArrayPattern') for (const p of pattern.elements) names(p, into);
  else if (pattern.type === 'AssignmentPattern') names(pattern.left, into);
  else if (pattern.type === 'RestElement') names(pattern.argument, into);
  return into;
}

// The test cut into its prelude and sections, each with its text, its Covers paths and the top-level
// names it declares (each with the text that declares it).
export function read(source) {
  const comments = [];
  const body = parse(source, { ecmaVersion: 'latest', sourceType: 'module', onComment: comments }).body;
  const marks = [];
  body.forEach((node, at) => {
    const label = heading(node);
    if (label !== null) marks.push({ at, label, start: node.start, end: node.end });
  });
  const closing = marks.at(-1);
  if (!closing || !closing.label.startsWith('The browser checks passed')) throw new Error('FAILED: the test has lost its closing line');
  const declares = (nodes) => {
    const found = new Map();
    for (const node of nodes) {
      const text = source.slice(node.start, node.end);
      if (node.type === 'FunctionDeclaration' || node.type === 'ClassDeclaration') found.set(node.id.name, text);
      if (node.type === 'VariableDeclaration') for (const d of node.declarations) for (const n of names(d.id)) found.set(n, text);
    }
    return found;
  };
  const sections = marks.slice(0, -1).map((m, index) => {
    const next = marks[index + 1];
    // The Covers lines: the comments right under the heading, the first starting "Covers:", and the
    // lines after it that start with two spaces.
    const own = comments.filter((c) => c.type === 'Line' && c.start > m.end && c.end <= next.start);
    const covers = [];
    const first = own.findIndex((c) => c.value.trim().startsWith('Covers:'));
    if (first >= 0) {
      covers.push(...own[first].value.trim().slice('Covers:'.length).split(/\s+/).filter(Boolean));
      let prev = own[first];
      for (const c of own.slice(first + 1)) {
        if (!c.value.startsWith('  ') || !/^\s*$/.test(source.slice(prev.end, c.start))) break;
        covers.push(...c.value.split(/\s+/).filter(Boolean));
        prev = c;
      }
    }
    return {
      index,
      label: m.label,
      text: source.slice(m.start, next.start),
      covers,
      declares: declares(body.slice(m.at + 1, next.at)),
    };
  });
  return { prelude: source.slice(0, marks[0].start), sections };
}

const mentions = (text, name) => new RegExp(`(?<![\\w$.])${name.replace(/\$/g, '\\$')}(?![\\w$])`).test(text);

export function choose(base, head, changed) {
  const why = new Map();
  const add = (s, words) => {
    if (!why.has(s.index)) why.set(s.index, []);
    why.get(s.index).push(words);
  };
  const stackHit = changed.filter((c) => STACK.some((p) => touches(c, p)) && !SERVER_OWN.some((p) => touches(c, p)));
  if (base && base.prelude !== head.prelude) stackHit.push(`${TEST} (its prelude)`);
  const was = new Map((base?.sections ?? []).map((s) => [s.label, s]));
  // Top-level names whose declaration is new or changed, by the section that declares them now.
  const baseNames = new Map();
  for (const s of base?.sections ?? []) for (const [n, t] of s.declares) baseNames.set(n, t);
  const changedNames = [];
  for (const s of head.sections) for (const [n, t] of s.declares) if (baseNames.get(n) !== t) changedNames.push({ name: n, in: s.index });
  for (const s of head.sections) {
    if (stackHit.length) add(s, `the stack (${stackHit.slice(0, 3).join(', ')}${stackHit.length > 3 ? ', ...' : ''})`);
    const before = was.get(s.label);
    if (!before) add(s, 'it is new, or its label is');
    else if (before.text !== s.text) add(s, 'its text changed');
    const used = changedNames.filter((n) => n.in !== s.index && mentions(s.text, n.name)).map((n) => n.name);
    if (used.length) add(s, `it uses ${used.slice(0, 4).join(', ')}${used.length > 4 ? ', ...' : ''}, which changed`);
    const covered = changed.filter((c) => s.covers.some((p) => touches(c, p)));
    if (covered.length) add(s, `it covers ${covered.slice(0, 3).join(', ')}${covered.length > 3 ? ', ...' : ''}`);
  }
  return why;
}

// The jobs that run the chosen sections: each alone on its saved state, or from the nearest section
// whose state before it is saved, through it.
export function jobs(sections, chosen, saved) {
  const hasState = (i) => i === 0 || saved(stateName(sections[i - 1].label));
  const ranges = [];
  for (const i of [...chosen].sort((a, b) => a - b)) {
    let start = i;
    while (!hasState(start)) start -= 1;
    ranges.push([start, i]);
  }
  // Ranges that overlap run as one, so no section runs twice.
  const merged = [];
  for (const [a, b] of ranges.sort((x, y) => x[0] - y[0] || x[1] - y[1])) {
    const last = merged.at(-1);
    if (last && a <= last[1]) last[1] = Math.max(last[1], b);
    else merged.push([a, b]);
  }
  return merged.map(([a, b]) => ({
    start: sections[a].label,
    stop: sections[b].label,
    sections: b - a + 1,
  }));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const arg = (name) => {
    const at = process.argv.indexOf(name);
    return at > 0 ? process.argv[at + 1] : undefined;
  };
  const head = read(fs.readFileSync(path.join(root, TEST), 'utf8'));
  const missing = head.sections.filter((s) => s.covers.length === 0).map((s) => s.label);
  if (missing.length) {
    console.error(`FAILED: these sections have no "// Covers:" line under their heading: ${missing.join('; ')}`);
    process.exit(1);
  }
  let chosen;
  if (process.argv.includes('--every')) {
    chosen = new Map(head.sections.map((s) => [s.index, ['every section, its state made anew']]));
  } else {
    const baseCommit = arg('--base');
    const changedFile = arg('--changed');
    if (!baseCommit || !changedFile) {
      console.error('usage: node select.mjs --base <commit> --changed <file> [--states <folder>] | --every');
      process.exit(2);
    }
    let baseText = null;
    try {
      baseText = execFileSync('git', ['show', `${baseCommit}:${TEST}`], { cwd: root, encoding: 'utf8', maxBuffer: 64 << 20 });
    } catch {
      console.error(`(the test is not at ${baseCommit}: every section is new)`);
    }
    const changed = fs.readFileSync(changedFile, 'utf8').split('\n').map((l) => l.trim()).filter(Boolean);
    chosen = choose(baseText === null ? null : read(baseText), head, changed);
    console.error(`${changed.length} paths changed since ${baseCommit}`);
  }
  for (const [i, words] of [...chosen].sort((a, b) => a[0] - b[0])) console.error(`  ${head.sections[i].label}: ${words.join('; ')}`);
  const states = arg('--states');
  const saved = (name) => Boolean(states) && fs.existsSync(path.join(states, name, 'meta.json'));
  const list = process.argv.includes('--every')
    ? [{ start: head.sections[0].label, stop: head.sections.at(-1).label, sections: head.sections.length }]
    : jobs(head.sections, chosen.keys(), saved);
  console.error(`${chosen.size} of ${head.sections.length} sections chosen, in ${list.length} jobs`);
  console.log(JSON.stringify(list));
}
