// Cuts the two-browser test, when it is one file (two_browsers.mjs as it was until issue #1484), into
// helpers.mjs and one file a section in sections/ (parts.mjs says how they run). The same text gives
// the same files every time.
//
//   node split.mjs --whole <file>
//       the test in <file> cut anew: helpers.mjs from its prelude, and sections/ (its files replaced)
//   node split.mjs --move [--mine <commit>] [--base <commit>] [--onto <commit>] [--prelude-done]
//       for a branch that changed the one-file test: run it after merging main in (while the merge
//       stops on two_browsers.mjs, or after). It reads the test at --mine (default HEAD: the branch
//       before the merge) and at --base (default: where the branch left --onto, which defaults to
//       the commit being merged, MERGE_HEAD, else origin/main), puts every section the branch added
//       into its own file in sections/ (named to run after the section it follows), writes each
//       section the branch changed into its file, removes each it removed, and puts --onto's
//       two_browsers.mjs back. A section changed on the branch and on main since, or a change to the
//       test's prelude (above its first heading), is named and nothing is written: make that change
//       by hand (the prelude's in helpers.mjs, then --prelude-done).
//   node split.mjs --list
//       each section's label and file, in the order they run
//
// A section is the text from its heading, a top-level console.log('\n<label>'), to the next heading;
// the last heading, "The browser checks passed.", is the closing line, which the runner adds
// (parts.mjs CLOSING) with the browser's close: an `await browser.close();` at the end of a section
// is left out of its file. The prelude, everything above the first heading, becomes helpers.mjs:
// the same text, less the old one-file test's hand-off to sections.mjs (two_browsers.mjs does that
// now), and with every name it declares or imports exported.
//
// Packages: acorn (MIT), pinned in package.json.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'acorn';
import { FILE, HELPERS, SECTIONS_DIR, fromDisk, heading, sectionFiles, sectionLabel } from './parts.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const TEST = 'two_browsers.mjs';
const fail = (words) => {
  throw new Error(`FAILED: ${words}`);
};

export const HELPERS_TOP =
  '// The two-browser test\'s helpers, which every section shares: two_browsers.mjs runs the sections\n' +
  '// in one scope with every name exported here (parts.mjs). Cut from the one-file test\'s prelude by\n' +
  '// split.mjs; edit it here.\n';

const isClose = (node) =>
  node.type === 'ExpressionStatement' &&
  node.expression.type === 'AwaitExpression' &&
  node.expression.argument.type === 'CallExpression' &&
  node.expression.argument.callee.type === 'MemberExpression' &&
  node.expression.argument.callee.object.name === 'browser' &&
  node.expression.argument.callee.property.name === 'close';

function bindings(pattern, into = []) {
  if (!pattern) return into;
  if (pattern.type === 'Identifier') into.push(pattern.name);
  else if (pattern.type === 'ObjectPattern') for (const p of pattern.properties) bindings(p.value ?? p.argument, into);
  else if (pattern.type === 'ArrayPattern') for (const p of pattern.elements) bindings(p, into);
  else if (pattern.type === 'AssignmentPattern') bindings(pattern.left, into);
  else if (pattern.type === 'RestElement') bindings(pattern.argument, into);
  return into;
}

// The one-file test cut into { prelude, sections: [{ label, text }] }, each section's text from its
// heading to the next (less an `await browser.close();` that ends it).
export function cut(source) {
  let body;
  try {
    body = parse(source, { ecmaVersion: 'latest', sourceType: 'module' }).body;
  } catch (error) {
    fail(`the one-file test does not read as JavaScript: ${error.message}`);
  }
  const marks = [];
  body.forEach((node, at) => {
    const label = heading(node);
    if (label !== null) marks.push({ at, label, start: node.start, end: node.end });
  });
  const closing = marks.at(-1);
  if (marks.length < 2 || !closing.label.startsWith('The browser checks passed')) fail('this is not the one-file test: it has no sections and closing line');
  if (source.slice(closing.end).trim() !== '') fail('the one-file test has more after its closing line');
  const sections = marks.slice(0, -1).map((m, i) => {
    const next = marks[i + 1];
    const nodes = body.slice(m.at, next.at);
    let text = source.slice(m.start, next.start);
    const last = nodes.at(-1);
    if (nodes.length > 1 && isClose(last)) {
      const from = last.start - m.start;
      const to = last.end - m.start + (text[last.end - m.start] === '\n' ? 1 : 0);
      text = text.slice(0, from) + text.slice(to);
    }
    return { label: m.label, text };
  });
  const seen = new Set();
  for (const s of sections) {
    if (seen.has(s.label)) fail(`two sections have the label "${s.label}"`);
    seen.add(s.label);
  }
  return { prelude: source.slice(0, marks[0].start), sections };
}

// helpers.mjs from the prelude: its text less the hand-off to sections.mjs, every name exported.
export function helpersText(prelude) {
  const body = parse(prelude, { ecmaVersion: 'latest', sourceType: 'module' }).body;
  let text = prelude;
  const hook = body.findIndex((n) => n.type === 'IfStatement' && prelude.slice(n.start, n.end).includes('__sectionsChild'));
  if (hook >= 0) text = prelude.slice(0, hook > 0 ? body[hook - 1].end : 0) + prelude.slice(body[hook].end);
  const names = [];
  for (const node of parse(text, { ecmaVersion: 'latest', sourceType: 'module' }).body) {
    if (node.type === 'ImportDeclaration') for (const s of node.specifiers) names.push(s.local.name);
    if (node.type === 'VariableDeclaration') for (const d of node.declarations) names.push(...bindings(d.id));
    if ((node.type === 'FunctionDeclaration' || node.type === 'ClassDeclaration') && node.id) names.push(node.id.name);
    if (/^Export/.test(node.type)) fail('the prelude already exports: it is not the one-file test\'s');
  }
  return `${HELPERS_TOP}${text.replace(/\n*$/, '\n')}\nexport { ${names.join(', ')} };\n`;
}

// Words of a label for a file name.
export const slug = (label) =>
  label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60)
    .replace(/-+$/, '') || 'section';

const pad = (n) => String(n).padStart(4, '0');
const number = (key) => Number(key.slice(0, 4));

// A key that sorts after `before` and before `after` (either null at an end), and is not `taken`.
export function keyBetween(before, after, taken = new Set()) {
  if (after === null) {
    for (let n = (before === null ? 0 : number(before)) + 10; n <= 9999; n += 10) if (!taken.has(pad(n))) return pad(n);
    fail(`no key is left after ${before}`);
  }
  const low = before === null ? 0 : number(before);
  const high = number(after);
  for (let n = Math.floor((low + high) / 2); n > low && n < high; n = n - 1) {
    const key = pad(n);
    if (!taken.has(key) && (before === null || key > before) && key < after) return key;
  }
  if (before !== null) {
    for (const c of 'abcdefghijklmnopqrstuvwxyz') {
      const key = before + c;
      if (key < after && !taken.has(key)) return key;
    }
  }
  fail(`no key sorts between ${before ?? 'the start'} and ${after}: rename a file of sections/ to make room`);
}

// The files of a whole cut: [{ name, text }] in order, ten apart.
export const wholeFiles = (sections) => sections.map((s, i) => ({ name: `${pad((i + 1) * 10)}-${slug(s.label)}.mjs`, text: s.text }));

const same = (a, b) => a.trimEnd() === b.trimEnd();

// The labels of `order` that are out of their place against `was` (both hold the same labels): the
// sections not in the longest run that keeps the old order are the ones that moved.
export function movedLabels(was, order) {
  const at = order.map((label) => was.indexOf(label));
  const run = at.map(() => 1);
  const from = at.map(() => -1);
  for (let i = 0; i < at.length; i += 1) {
    for (let j = 0; j < i; j += 1) {
      if (at[j] < at[i] && run[j] + 1 > run[i]) {
        run[i] = run[j] + 1;
        from[i] = j;
      }
    }
  }
  let end = run.indexOf(Math.max(0, ...run));
  const kept = new Set();
  for (; end >= 0; end = from[end]) kept.add(order[end]);
  return order.filter((label) => !kept.has(label));
}

// What a branch's changes to the one-file test do to the sections now in sections/: `base` and
// `mine` are cut() of the test where the branch left main and on the branch; `current` the files
// now ([{ name, text }], in order). Returns { writes: [{ name, text }], removes: [name], conflicts:
// [words], notes: [words] }; with a conflict, nothing is to be written.
export function planMove({ base, mine, current, preludeDone = false }) {
  const conflicts = [];
  const notes = [];
  if (base.prelude !== mine.prelude && !preludeDone) {
    conflicts.push(`the branch changed the test's prelude (above its first heading): make that change in ${HELPERS} by hand, then run this again with --prelude-done`);
  }
  const files = current.map((f) => ({ ...f, label: sectionLabel(f.name, f.text), key: f.name.match(FILE)[1] }));
  const byLabel = () => new Map(files.map((f) => [f.label, f]));
  const baseText = new Map(base.sections.map((s) => [s.label, s.text]));
  const mineLabels = new Set(mine.sections.map((s) => s.label));
  const writes = new Map();
  const removes = [];
  // Sections the branch moved, whether or not it changed their text: the order is the files' names,
  // and this does not rename a file, so the move is refused in words (nothing is written).
  const common = base.sections.map((s) => s.label).filter((label) => mineLabels.has(label));
  for (const label of movedLabels(common, mine.sections.map((s) => s.label).filter((l) => common.includes(l)))) {
    conflicts.push(`"${label}": the branch moved it (its place among the sections changed), and a move is not carried over: put it back where it was on the branch, then move its file in ${SECTIONS_DIR}/ by hand (rename it to a key between its new neighbours)`);
  }
  // Sections the branch removed (or relabelled).
  for (const s of base.sections) {
    if (mineLabels.has(s.label)) continue;
    const f = byLabel().get(s.label);
    if (!f) continue;
    if (!same(f.text, s.text)) conflicts.push(`"${s.label}": the branch removed or relabelled it, and main changed it since (${SECTIONS_DIR}/${f.name})`);
    else {
      removes.push(f.name);
      files.splice(files.indexOf(f), 1);
      notes.push(`removed ${SECTIONS_DIR}/${f.name} ("${s.label}")`);
    }
  }
  // Sections the branch changed or added, in its order, so one added after another added lands after it.
  mine.sections.forEach((s, i) => {
    const f = byLabel().get(s.label);
    if (baseText.has(s.label)) {
      if (same(baseText.get(s.label), s.text)) return;
      if (!f) return void conflicts.push(`"${s.label}": the branch changed it, and main has no section of that label now`);
      if (same(f.text, s.text)) return;
      if (!same(f.text, baseText.get(s.label))) return void conflicts.push(`"${s.label}": changed on the branch and on main since (${SECTIONS_DIR}/${f.name})`);
      f.text = s.text;
      writes.set(f.name, f);
      notes.push(`changed ${SECTIONS_DIR}/${f.name} ("${s.label}")`);
      return;
    }
    if (f) {
      if (!same(f.text, s.text)) conflicts.push(`"${s.label}": added on the branch and on main, differently (${SECTIONS_DIR}/${f.name})`);
      return;
    }
    // New: after the nearest section before it on the branch that is in sections/ now.
    let prev = null;
    for (let j = i - 1; j >= 0 && !prev; j -= 1) prev = byLabel().get(mine.sections[j].label) ?? null;
    const at = prev ? files.indexOf(prev) + 1 : 0;
    const next = files[at] ?? null;
    const key = keyBetween(prev?.key ?? null, next?.key ?? null, new Set(files.map((x) => x.key)));
    const added = { name: `${key}-${slug(s.label)}.mjs`, text: s.text, label: s.label, key };
    files.splice(at, 0, added);
    writes.set(added.name, added);
    notes.push(`added ${SECTIONS_DIR}/${added.name} ("${s.label}"), after ${prev ? `"${prev.label}"` : 'the start'}`);
  });
  return {
    writes: conflicts.length ? [] : [...writes.values()].map(({ name, text }) => ({ name, text })),
    removes: conflicts.length ? [] : removes,
    conflicts,
    notes,
  };
}

// Counts of `check(` and `pass(` in some texts.
export const counts = (texts) => {
  const all = texts.join('\n');
  return { check: all.split('check(').length - 1, pass: all.split('pass(').length - 1 };
};

const sectionsFolder = path.join(here, SECTIONS_DIR);
const readFolder = () =>
  sectionFiles(fs.existsSync(sectionsFolder) ? fs.readdirSync(sectionsFolder) : []).map((name) => ({
    name,
    text: fs.readFileSync(path.join(sectionsFolder, name), 'utf8'),
  }));

function whole(file) {
  const source = fs.readFileSync(file, 'utf8');
  const { prelude, sections } = cut(source);
  const files = wholeFiles(sections);
  const names = new Set();
  for (const f of files) {
    if (names.has(f.name)) fail(`two sections make one file name, ${f.name}`);
    names.add(f.name);
  }
  fs.mkdirSync(sectionsFolder, { recursive: true });
  for (const old of fs.readdirSync(sectionsFolder)) if (FILE.test(old)) fs.rmSync(path.join(sectionsFolder, old));
  for (const f of files) fs.writeFileSync(path.join(sectionsFolder, f.name), f.text);
  const helpers = helpersText(prelude);
  fs.writeFileSync(path.join(here, HELPERS), helpers);
  const made = fromDisk(here);
  const before = counts([source]);
  const after = counts([helpers, ...readFolder().map((f) => f.text)]);
  console.log(`${files.length} sections written to ${SECTIONS_DIR}/, and ${HELPERS}; the test runs ${made.parts.length} sections`);
  console.log(`check( ${before.check} before, ${after.check} after; pass( ${before.pass} before, ${after.pass} after`);
}

function git(args, { allowFail = false } = {}) {
  const r = spawnSync('git', args, { cwd: here, encoding: 'utf8', maxBuffer: 256 << 20 });
  if (r.status !== 0 && !allowFail) fail(`git ${args.join(' ')}: ${r.stderr.trim()}`);
  return r.status === 0 ? r.stdout : null;
}

function move(argv) {
  const arg = (name) => {
    const at = argv.indexOf(name);
    return at >= 0 ? argv[at + 1] : undefined;
  };
  const top = git(['rev-parse', '--show-toplevel']).trim();
  const testPath = path.relative(top, path.join(here, TEST)).split(path.sep).join('/');
  const onto = arg('--onto') ?? (git(['rev-parse', '-q', '--verify', 'MERGE_HEAD'], { allowFail: true }) ? 'MERGE_HEAD' : 'origin/main');
  const mine = arg('--mine') ?? 'HEAD';
  const base = arg('--base') ?? git(['merge-base', mine, onto]).trim();
  const show = (ref) => git(['show', `${ref}:${testPath}`], { allowFail: true });
  const mineText = show(mine);
  const baseText = show(base);
  if (mineText === null || baseText === null) fail(`the test is not at ${mineText === null ? mine : base}`);
  const isOneFile = (text) => {
    try {
      cut(text);
      return true;
    } catch {
      return false;
    }
  };
  if (!isOneFile(mineText)) return void console.log(`The test at ${mine} is not one file: nothing to move.`);
  if (!isOneFile(baseText)) fail(`the test at ${base} (where ${mine} left ${onto}) is not one file: name the commit with --base`);
  const runner = show(onto);
  if (runner === null || isOneFile(runner)) fail(`the test at ${onto} is not split yet`);
  const plan = planMove({ base: cut(baseText), mine: cut(mineText), current: readFolder(), preludeDone: argv.includes('--prelude-done') });
  if (plan.conflicts.length) {
    console.error(`Nothing written. Do these by hand:\n  ${plan.conflicts.join('\n  ')}`);
    process.exitCode = 1;
    return;
  }
  for (const name of plan.removes) fs.rmSync(path.join(sectionsFolder, name));
  for (const f of plan.writes) fs.writeFileSync(path.join(sectionsFolder, f.name), f.text);
  fs.writeFileSync(path.join(here, TEST), runner);
  fromDisk(here);
  console.log(plan.notes.length ? plan.notes.join('\n') : 'The branch changed no section.');
  console.log(`${TEST} is ${onto}'s again. Then: git add ${SECTIONS_DIR} ${TEST} (in this folder), and finish the merge.`);
}

function list() {
  const { parts } = fromDisk(here);
  parts.forEach((p, i) => console.log(`${String(i + 1).padStart(3)}  ${p.label}  ->  ${p.file}`));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  try {
    if (argv[0] === '--whole' && argv[1]) whole(path.resolve(argv[1]));
    else if (argv[0] === '--move') move(argv);
    else if (argv[0] === '--list') list();
    else {
      console.error('usage: node split.mjs --whole <file> | --move [--mine <commit>] [--base <commit>] [--onto <commit>] [--prelude-done] | --list');
      process.exitCode = 2;
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
