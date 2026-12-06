// The tests of parts.mjs (the test's parts made one module) and split.mjs (the one-file test cut into
// them, and a branch's sections moved): `node --test split.test.mjs`. The workflow's plan job runs
// them with the plan's own tests.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { CLOSING, FILE, assemble, exportsOf, fromDisk, header, mapStack, sectionFiles, sectionLabel, where } from './parts.mjs';
import { counts, cut, helpersText, keyBetween, movedLabels, planMove, slug, wholeFiles } from './split.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));

// A one-file test as the test was before the split: a prelude with the hand-off to sections.mjs,
// sections, the browser closed at the end of the last, and the closing line.
const PRELUDE = [
  '// A made-up test.',
  "import { execSync } from 'node:child_process';",
  '',
  '// The hand-off.',
  'if (!globalThis.__sectionsChild && (process.env.SAVE_SECTIONS || process.env.START_AT)) {',
  "  await (await import('./sections.mjs')).runSections(import.meta.url);",
  '  process.exit(0);',
  '}',
  '',
  'const base = 1;',
  'const browser = { close: async () => {} };',
  'function check(ok, label) {',
  '  if (!ok) throw new Error(label);',
  '}',
  'const [first, second] = [1, 2];',
  '',
].join('\n');
const section = (label, body) => `console.log('\\n   ${label}');\n// Covers: app/a.js\n${body}\n\n`;
const PASSED = "console.log('\\nThe browser checks passed.');\n";
const oneFile = (sections, prelude = PRELUDE) =>
  `${prelude}${sections.map(([label, body]) => section(label, body)).join('')}await browser.close();\n${PASSED}`;
const three = [
  ['One', "check(base === 1, 'one');"],
  ['Two', "const two = 2;\ncheck(two === 2, 'two');"],
  ['Three', "check(two + first === 3, 'three');"],
];

// 1. The cut.

test('the one-file test is cut at its headings, the browser closed after the closing line', () => {
  const source = oneFile(three);
  const { prelude, sections } = cut(source);
  assert.equal(prelude, PRELUDE);
  assert.deepEqual(sections.map((s) => s.label), ['One', 'Two', 'Three']);
  assert.equal(sections[1].text, section(...three[1]));
  assert.equal(sections[2].text, section(...three[2]), 'the last section leaves its `await browser.close();` to the closing lines');
  const helpers = helpersText(prelude);
  const { text, header: top } = assemble(helpers, wholeFiles(sections));
  const after = source.slice(prelude.length);
  assert.equal(text.slice(top.length), after.replace(`await browser.close();\n${PASSED}`, '') + CLOSING, 'the module is the test after its prelude, line for line');
  assert.equal(CLOSING, `await browser.close();\n${PASSED}`, 'the browser is closed, and then the closing line says the checks passed');
});

test('helpers.mjs is the prelude less the hand-off, with every name it declares or imports exported', () => {
  const helpers = helpersText(PRELUDE);
  assert.ok(!helpers.includes('__sectionsChild') && !helpers.includes('The hand-off'), helpers);
  assert.ok(helpers.includes("import { execSync } from 'node:child_process';\n\nconst base = 1;"), helpers);
  assert.deepEqual(exportsOf(helpers), ['execSync', 'base', 'browser', 'check', 'first', 'second']);
  assert.equal(header(helpers), "import { execSync, base, browser, check, first, second } from './helpers.mjs';\n");
  assert.throws(() => helpersText('export const x = 1;\n'), /already exports/);
});

test('the cut refuses what is not the one-file test, and two sections of one label', () => {
  assert.throws(() => cut("const x = 1;\n"), /not the one-file test/);
  assert.throws(() => cut(oneFile([three[0], three[0]])), /two sections have the label "One"/);
  assert.throws(() => cut(`${oneFile(three)}const late = 1;\n`), /more after its closing line/);
});

test('the files of a whole cut are ten apart, named after their labels', () => {
  // The heading is source text in single quotes, so its apostrophe is escaped there; the label is read without it.
  const { sections } = cut(oneFile([...three, ["Doors at a wall\\'s top, end and height", 'check(true, "d");']]));
  assert.equal(sections[3].label, "Doors at a wall's top, end and height");
  const files = wholeFiles(sections);
  assert.deepEqual(files.map((f) => f.name), ['0010-one.mjs', '0020-two.mjs', '0030-three.mjs', '0040-doors-at-a-wall-s-top-end-and-height.mjs']);
  for (const f of files) assert.ok(FILE.test(f.name), f.name);
  assert.equal(slug('3. Two browsers each see the other\'s edit in under 200 ms'), '3-two-browsers-each-see-the-other-s-edit-in-under-200-ms');
  assert.ok(slug('x'.repeat(200)).length <= 60);
});

test('the counts of check( and pass( are of every text given', () => {
  assert.deepEqual(counts(['check(a); pass(b);', 'check(c)']), { check: 2, pass: 1 });
});

// 2. A section's file, and the module.

test('a section file must start with its heading, hold one section, and import nothing', () => {
  const ok = "console.log('\\n   Good');\ncheck(true, 'g');\n";
  assert.equal(sectionLabel('0010-good.mjs', ok), 'Good');
  assert.throws(() => sectionLabel('good.mjs', ok), /is not named/);
  assert.throws(() => sectionLabel('0010-Good.mjs', ok), /is not named/);
  assert.throws(() => sectionLabel('0010-good.mjs', ok.trimEnd()), /new line/);
  assert.throws(() => sectionLabel('0010-good.mjs', `// above\n${ok}`), /does not start with its heading/);
  assert.throws(() => sectionLabel('0010-good.mjs', "check(true, 'g');\n"), /does not start with its heading/);
  assert.throws(() => sectionLabel('0010-good.mjs', `${ok}console.log('\\n   Another');\n`), /second heading, "Another"/);
  assert.throws(() => sectionLabel('0010-good.mjs', `${ok}import x from 'y';\n`), /imports or exports/);
  assert.throws(() => sectionLabel('0010-good.mjs', `${ok}export const y = 1;\n`), /imports or exports/);
  assert.throws(() => sectionLabel('0010-good.mjs', "console.log('\\nThe browser checks passed.');\n"), /closing line/);
  assert.throws(() => sectionLabel('0010-good.mjs', `${ok}const (;\n`), /does not read as JavaScript/);
  // A heading inside a block is part of the section (the server killed mid-edit, in section 3).
  assert.equal(sectionLabel('0010-good.mjs', `${ok}if (x) {\n  console.log('\\n5. Inside');\n}\n`), 'Good');
});

test('the module is the header, each file in order, and the closing lines; a line maps back to its file', () => {
  const helpers = 'const check = () => {};\nconst browser = {};\nexport { check, browser };\n';
  const files = [
    { name: '0010-a.mjs', text: "console.log('\\n   A');\ncheck();\n" },
    { name: '0020-b.mjs', text: "console.log('\\n   B');\n\ncheck();\n" },
  ];
  const { text, parts } = assemble(helpers, files);
  assert.equal(text, `import { check, browser } from './helpers.mjs';\n${files[0].text}${files[1].text}${CLOSING}`);
  assert.deepEqual(parts, [
    { file: 'sections/0010-a.mjs', label: 'A', line: 2, lines: 2 },
    { file: 'sections/0020-b.mjs', label: 'B', line: 4, lines: 3 },
  ]);
  assert.deepEqual(where(parts, 6), { file: 'sections/0020-b.mjs', label: 'B', line: 3 });
  assert.equal(where(parts, 1), null, 'the header is no section');
  assert.equal(where(parts, 7), null, 'nor are the closing lines');
  const stack = 'Error: FAILED: x\n    at check (file:///w/helpers.mjs:40:19)\n    at file:///w/two_browsers.sections.mjs:6:1\n    at /w/two_browsers.sections.mjs:3';
  assert.equal(
    mapStack(stack, 'two_browsers.sections.mjs', parts),
    'Error: FAILED: x\n    at check (file:///w/helpers.mjs:40:19)\n    at sections/0020-b.mjs:3:1\n    at sections/0010-a.mjs:2',
  );
  assert.throws(() => assemble(helpers, [files[0], { name: '0030-a.mjs', text: files[0].text }]), /have one label, "A"/);
});

// 3. The real test.

test('the real test: every section file is sound, and cut again it gives the same sections', () => {
  const { text, header: top, parts } = fromDisk(here);
  assert.ok(parts.length > 70, `${parts.length} sections`);
  const files = parts.map((p) => fs.readFileSync(path.join(here, p.file), 'utf8'));
  const helpers = fs.readFileSync(path.join(here, 'helpers.mjs'), 'utf8');
  // As one file again (the browser closed before the closing line, as it was), the cut finds them.
  const again = cut(`${top}${files.join('')}await browser.close();\n${PASSED}`);
  assert.deepEqual(again.sections.map((s) => s.text), files);
  assert.deepEqual(again.sections.map((s) => s.label), parts.map((p) => p.label));
  assert.equal(text, `${top}${files.join('')}${CLOSING}`);
  // Every check and pass is in a file the test runs.
  const runner = fs.readFileSync(path.join(here, 'two_browsers.mjs'), 'utf8');
  assert.deepEqual(counts([runner]), { check: 0, pass: 0 }, 'the runner holds no check of its own');
  assert.ok(counts([helpers, ...files]).check > 800);
});

// 4. Keys between two files.

test('a key sorts between its neighbours, by number while there is room, then by letter', () => {
  assert.equal(keyBetween('0430', '0440'), '0435');
  assert.equal(keyBetween('0430', '0432'), '0431');
  assert.equal(keyBetween('0430', '0431'), '0430a');
  assert.equal(keyBetween('0430', '0431', new Set(['0430a'])), '0430b');
  assert.equal(keyBetween('0430a', '0431'), '0430aa');
  assert.equal(keyBetween('0730', null), '0740');
  assert.equal(keyBetween('0730', null, new Set(['0740'])), '0750');
  assert.equal(keyBetween('0730b', null), '0740');
  assert.equal(keyBetween(null, '0010'), '0005');
  assert.equal(keyBetween(null, null), '0010');
  assert.throws(() => keyBetween('0430', '0430a'), /no key sorts between/);
  for (const [a, b] of [['0430', '0440'], ['0430', '0431'], ['0430a', '0431'], [null, '0010']]) {
    const k = keyBetween(a, b);
    assert.ok((a === null || `${a}-x` < `${k}-x`) && `${k}-x` < `${b}-x`, `${a} < ${k} < ${b} as file names`);
  }
});

// 5. A branch's sections moved into the split test.

const cutOf = (sections, prelude) => cut(oneFile(sections, prelude));
const folderOf = (sections) => wholeFiles(cutOf(sections).sections);

test('a section the branch added at the end goes after the last file, its close left to the closing lines', () => {
  const base = cutOf(three);
  const mine = cutOf([...three, ['Four', "check(true, 'four');"]]);
  const plan = planMove({ base, mine, current: folderOf(three) });
  assert.deepEqual(plan.conflicts, []);
  assert.deepEqual(plan.writes, [{ name: '0040-four.mjs', text: section('Four', "check(true, 'four');") }]);
  assert.deepEqual(plan.removes, []);
});

test('sections added in the middle go between their neighbours, one after another', () => {
  const base = cutOf(three);
  const mine = cutOf([three[0], ['New A', 'check(1, "a");'], ['New B', 'check(1, "b");'], three[1], three[2]]);
  const plan = planMove({ base, mine, current: folderOf(three) });
  assert.deepEqual(plan.writes.map((f) => f.name), ['0015-new-a.mjs', '0017-new-b.mjs']);
  const first = cutOf([['Zero', 'check(1, "z");'], ...three]);
  assert.deepEqual(planMove({ base, mine: first, current: folderOf(three) }).writes.map((f) => f.name), ['0005-zero.mjs']);
});

test("a section the branch changed is written to its file, unless main changed it too", () => {
  const base = cutOf(three);
  const mine = cutOf([three[0], ['Two', "const two = 2;\ncheck(two === 2, 'two, changed');"], three[2]]);
  const plan = planMove({ base, mine, current: folderOf(three) });
  assert.deepEqual(plan.writes.map((f) => f.name), ['0020-two.mjs']);
  assert.ok(plan.writes[0].text.includes('two, changed'));
  const onMain = folderOf([three[0], ['Two', "const two = 2;\ncheck(two === 2, 'two, on main');"], three[2]]);
  const both = planMove({ base, mine, current: onMain });
  assert.deepEqual(both.writes, [], 'nothing is written on a conflict');
  assert.match(both.conflicts.join(), /"Two": changed on the branch and on main/);
  // Blank lines at a section's end are no change (a section added after it moves the next heading).
  const spaced = cutOf([three[0], [three[1][0], `${three[1][1]}\n\n`], three[2]]);
  assert.deepEqual(planMove({ base, mine: spaced, current: folderOf(three) }).writes, []);
});

test('a section the branch removed is removed, unless main changed it', () => {
  const base = cutOf(three);
  const mine = cutOf([three[0], three[2]]);
  assert.deepEqual(planMove({ base, mine, current: folderOf(three) }).removes, ['0020-two.mjs']);
  const onMain = folderOf([three[0], ['Two', 'check(2, "main");'], three[2]]);
  assert.match(planMove({ base, mine, current: onMain }).conflicts.join(), /"Two": the branch removed or relabelled it/);
});

test('a section main added since stays, and one added on both is the same or a conflict', () => {
  const base = cutOf(three);
  const mine = cutOf([...three, ['Four', 'check(4, "mine");']]);
  const onMain = folderOf([...three, ['Main', 'check(5, "main");']]);
  const plan = planMove({ base, mine, current: onMain });
  assert.deepEqual(plan.writes.map((f) => f.name), ['0035-four.mjs'], 'after the section before it on the branch');
  assert.deepEqual(plan.removes, []);
  const same = folderOf([...three, ['Four', 'check(4, "mine");']]);
  assert.deepEqual(planMove({ base, mine, current: same }).writes, []);
  const other = folderOf([...three, ['Four', 'check(4, "other");']]);
  assert.match(planMove({ base, mine, current: other }).conflicts.join(), /"Four": added on the branch and on main, differently/);
});

test("a change to the prelude is the branch's to make in helpers.mjs", () => {
  const base = cutOf(three);
  const mine = cutOf(three, PRELUDE.replace('const base = 1;', 'const base = 2;'));
  assert.match(planMove({ base, mine, current: folderOf(three) }).conflicts.join(), /changed the test's prelude/);
  assert.deepEqual(planMove({ base, mine, current: folderOf(three), preludeDone: true }).conflicts, []);
});

test('a section the branch moved is refused in words, with its text changed or not, and nothing is written', () => {
  const base = cutOf(three);
  const moved = cutOf([three[2], three[0], three[1]]);
  const plan = planMove({ base, mine: moved, current: folderOf(three) });
  assert.deepEqual(plan.writes, []);
  assert.deepEqual(plan.removes, []);
  assert.equal(plan.conflicts.length, 1, plan.conflicts.join());
  assert.match(plan.conflicts[0], /"Three": the branch moved it .* a move is not carried over/);
  // Moved and changed: its new text is not written either, for the whole is refused.
  const both = cutOf([['Three', "check(two + first === 3, 'three, changed');"], three[0], three[1]]);
  const again = planMove({ base, mine: both, current: folderOf(three) });
  assert.deepEqual(again.writes, []);
  assert.match(again.conflicts.join(), /"Three": the branch moved it/);
  // A section added, or one removed, is no move; a section kept in its order is not named.
  assert.deepEqual(planMove({ base, mine: cutOf([three[0], ['New', 'check(1, "n");'], three[1], three[2]]), current: folderOf(three) }).conflicts, []);
  assert.deepEqual(planMove({ base, mine: cutOf([three[0], three[2]]), current: folderOf(three) }).conflicts, []);
});

test('the sections out of their old order are the ones outside the longest run that kept it', () => {
  assert.deepEqual(movedLabels(['A', 'B', 'C'], ['A', 'B', 'C']), []);
  assert.deepEqual(movedLabels(['A', 'B', 'C', 'D'], ['C', 'A', 'B', 'D']), ['C']);
  assert.deepEqual(movedLabels(['A', 'B', 'C', 'D'], ['A', 'D', 'B', 'C']), ['D']);
  assert.deepEqual(movedLabels(['A', 'B', 'C', 'D'], ['B', 'A', 'D', 'C']).length, 2);
  assert.deepEqual(movedLabels([], []), []);
});

// 5b. What sections/ may hold.

test('a file in sections/ that is not a section file is refused, never skipped', () => {
  assert.deepEqual(sectionFiles(['0020-b.mjs', '0010-a.mjs']), ['0010-a.mjs', '0020-b.mjs']);
  assert.throws(() => sectionFiles(['0010-a.mjs', 'notes.md']), /sections\/notes\.md is not a section's file/);
  assert.throws(() => sectionFiles(['0010-a.mjs', 'old/0020-b.mjs']), /sections\/old\/0020-b\.mjs is not a section's file/);
  assert.throws(() => sectionFiles(['0010-a.mjs', 'old\\b.mjs']), /is not a section's file/);
  assert.throws(() => sectionFiles(['0010-a.mjs', 'folder']), /sections\/folder is not a section's file/);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stray-'));
  try {
    fs.mkdirSync(path.join(dir, 'sections'));
    fs.writeFileSync(path.join(dir, 'helpers.mjs'), 'export {};\n');
    fs.writeFileSync(path.join(dir, 'sections/0010-a.mjs'), "console.log('\\nA');\n");
    fs.writeFileSync(path.join(dir, 'sections/0020-b.txt'), 'left over\n');
    assert.throws(() => fromDisk(dir), /sections\/0020-b\.txt is not a section's file/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

// 6. --move on a real merge, as a branch runs it.

test('--move, run while a merge of main stops on two_browsers.mjs, moves the branch\'s sections and puts main\'s runner back', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'split-move-'));
  try {
    const folder = path.join(dir, 'projects/spare-construct/server/tests/browser');
    fs.mkdirSync(folder, { recursive: true });
    for (const f of ['split.mjs', 'parts.mjs']) fs.copyFileSync(path.join(here, f), path.join(folder, f));
    fs.symlinkSync(path.join(here, 'node_modules'), path.join(folder, 'node_modules'), 'junction');
    fs.writeFileSync(path.join(dir, '.gitignore'), 'node_modules\n');
    const git = (...args) => {
      const r = spawnSync('git', args, { cwd: dir, encoding: 'utf8' });
      return { ok: r.status === 0, out: `${r.stdout}${r.stderr}` };
    };
    const must = (...args) => {
      const r = git(...args);
      assert.ok(r.ok, `git ${args.join(' ')}: ${r.out}`);
      return r.out;
    };
    must('init', '-q', '-b', 'main');
    must('config', 'user.email', 'test@example.test');
    must('config', 'user.name', 'Test');
    must('config', 'commit.gpgsign', 'false');
    const write = (file, text) => fs.writeFileSync(path.join(folder, file), text);
    write('two_browsers.mjs', oneFile(three));
    must('add', '-A');
    must('commit', '-q', '-m', 'one file');
    // The branch: a section added at the end, and a change to "Two".
    must('switch', '-q', '-c', 'lane');
    write('two_browsers.mjs', oneFile([three[0], ['Two', "const two = 2;\ncheck(two === 2, 'two, on the branch');"], three[2], ['Four', 'check(4, "four");']]));
    must('commit', '-q', '-am', 'lane');
    // Main: the split, then a change to "One".
    must('switch', '-q', 'main');
    const node = (...args) => spawnSync(process.execPath, [path.join(folder, 'split.mjs'), ...args], { cwd: folder, encoding: 'utf8' });
    fs.writeFileSync(path.join(dir, 'one-file.mjs'), oneFile(three));
    const whole = node('--whole', path.join(dir, 'one-file.mjs'));
    assert.equal(whole.status, 0, `${whole.stdout}${whole.stderr}`);
    fs.rmSync(path.join(dir, 'one-file.mjs'));
    const RUNNER = "import { runSections } from './sections.mjs';\nawait runSections();\n";
    write('two_browsers.mjs', RUNNER);
    write('sections/0010-one.mjs', section('One', "check(base === 1, 'one, on main');"));
    must('add', '-A');
    must('commit', '-q', '-m', 'split');
    // The branch merges main in: two_browsers.mjs conflicts.
    must('switch', '-q', 'lane');
    assert.equal(git('merge', '-q', 'main').ok, false, 'the merge stops on two_browsers.mjs');
    const moved = node('--move');
    assert.equal(moved.status, 0, `${moved.stdout}${moved.stderr}`);
    assert.equal(fs.readFileSync(path.join(folder, 'two_browsers.mjs'), 'utf8'), RUNNER, "main's runner is back");
    const names = fs.readdirSync(path.join(folder, 'sections')).sort();
    assert.deepEqual(names, ['0010-one.mjs', '0020-two.mjs', '0030-three.mjs', '0040-four.mjs']);
    const read = (name) => fs.readFileSync(path.join(folder, 'sections', name), 'utf8');
    assert.ok(read('0010-one.mjs').includes('one, on main'), "main's change to One is kept");
    assert.ok(read('0020-two.mjs').includes('two, on the branch'), "the branch's change to Two is in its file");
    assert.equal(read('0040-four.mjs'), section('Four', 'check(4, "four");'));
    must('add', '-A');
    must('commit', '-q', '--no-edit');
    // Run again on the merged branch: nothing more to move.
    const again = node('--move', '--mine', 'HEAD^1', '--onto', 'main');
    assert.equal(again.status, 0, `${again.stdout}${again.stderr}`);
    assert.equal(git('status', '--porcelain').out, '', 'running it again changes nothing');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
