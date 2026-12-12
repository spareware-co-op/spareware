// Runs the two-browser test's sections (two_browsers.mjs hands every run here): every section in
// order, or one, or from one, and saves the state each section leaves when asked.
//
//   SAVE_SECTIONS=<folder>  after each section, save what is needed to rebuild the state it leaves
//   START_AT=<label>        run from that section, on the state saved after the section before it
//   ONLY=1                  with START_AT: run that section alone, then stop
//   STOP_AT=<label>         with START_AT: run from it through that section, then stop
//   START_AT=?              list the section labels and stop
//
// The test is helpers.mjs and the files in sections/, one module when it runs (parts.mjs puts it
// together); a section is what follows a heading line, console.log('\n<label>'), at its top level,
// and is one file. The module is read here as source and cut into sections with a parser (acorn,
// MIT); the sections themselves are never edited. The module this runs is written beside the test
// (two_browsers.sections.mjs, line for line the same as the one parts.mjs makes) and run; a place in
// it, in a failure's stack, is named by the section's file and its own line. For the sections before
// the start, it keeps their helper functions, signs the people in again where a later section uses
// their page, and sets every other top-level value from what the saved state holds; their actions
// are not run. With neither START_AT nor SAVE_SECTIONS set, every section runs, in order.
//
// The server's state is saved through its own backup command (spare-server backup, every key, so
// the edit logs with them, and every file; see src/backup.rs), by STACK_SAVE, which the runner sets
// (it takes a state's name last). The runner restores a state the same way (spare-server restore)
// into empty stores and starts the server before this test starts; SECTIONS_PLAN=1 only says
// which state is wanted, and checks its stamp, so a refusal comes before anything is built.
//
// A person's page is not in the server's state: it holds which view it has open. After each section
// the state also keeps, for each signed-in page, the view that page shows (the model view open in
// its plan pane, else the floor plan or 3D view), and a started run opens the same view again on
// the fresh page before its first section, as the full run has it at that point. Without that, a
// section's reads of the open view (the plan, the dimensions) never happen in a started run, and
// a fault that needs them passes alone and fails in the whole run.
//
// A saved state carries a stamp: the text of helpers.mjs and of the sections up to the end of its
// section (an edit to a helper refuses the states, as one to a section does), and the code
// it was made from (SECTION_CODE, which the runner sets: the commit the branch last took from main,
// and the engine). A state whose stamp is not the current one is refused, in words.
//
// A state is named after its section's label (a hash of it), so a section added in the middle of
// the test leaves the others' states where they were. In the workflow the states are carried from
// one main commit to the next (SECTION_STATES_CARRIED=1): a run goes from the first section a change
// reaches to the end of the test and saves every state from there on anew, and the states before it
// stay as they were saved, from older code. There a state's code is not checked against this run's
// commit; in its place, the workflow's plan (select.mjs) has measured the change from the commit
// those states were saved at (PLAN_BASE, which must be STATES_COMMIT) and found no change that
// reaches a section before the start. The rest of the stamp is still checked: the state was saved
// after the section before the start (its label), from the same text of the test up to there, on
// the same engine.
import { execSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parse } from 'acorn';
import { fromDisk, heading, lines, mapStack } from './parts.mjs';

export { heading };

// Written straight to the log, so a line is there even if the process ends abruptly.
const note = (words) => fs.writeSync(1, `${words}\n`);
const fail = (words) => {
  throw new Error(`FAILED: ${words}`);
};
const sha = (text) => createHash('sha256').update(text).digest('hex').slice(0, 16);
export const stateName = (label) => `s-${sha(label).slice(0, 12)}`;
const keepLines = (text, count = lines(text)) => '\n'.repeat(count);

const isFunction = (init) => init && (init.type === 'ArrowFunctionExpression' || init.type === 'FunctionExpression');
const isBrowserClose = (node) =>
  node.type === 'ExpressionStatement' &&
  node.expression.type === 'AwaitExpression' &&
  node.expression.argument.type === 'CallExpression' &&
  node.expression.argument.callee.type === 'MemberExpression' &&
  node.expression.argument.callee.object.name === 'browser' &&
  node.expression.argument.callee.property.name === 'close';
const isSignIn = (init) =>
  init?.type === 'AwaitExpression' &&
  init.argument.type === 'CallExpression' &&
  init.argument.callee.type === 'Identifier' &&
  init.argument.callee.name === 'signIn';

function bindings(pattern, into = []) {
  if (pattern.type === 'Identifier') into.push(pattern.name);
  else if (pattern.type === 'ObjectPattern') for (const p of pattern.properties) bindings(p.value ?? p.argument, into);
  else if (pattern.type === 'ArrayPattern') for (const p of pattern.elements) if (p) bindings(p, into);
  else if (pattern.type === 'AssignmentPattern') bindings(pattern.left, into);
  else if (pattern.type === 'RestElement') bindings(pattern.argument, into);
  return into;
}

// What a state keeps of a value: plain data only (numbers, text, lists and plain objects of
// those). Pages, locators, maps and the like are left out: a section that needs one sets it up.
function plain(value, depth = 0) {
  if (value === null || ['string', 'number', 'boolean'].includes(typeof value)) return { value };
  if (depth > 12) return null;
  if (Array.isArray(value)) {
    const items = value.map((v) => plain(v, depth + 1));
    return items.every(Boolean) ? { value: items.map((i) => i.value) } : null;
  }
  if (typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype) {
    const out = {};
    for (const [k, v] of Object.entries(value)) {
      const kept = plain(v, depth + 1);
      if (!kept) return null;
      out[k] = kept.value;
    }
    return { value: out };
  }
  return null;
}

// Why a saved state may not be started from, in words, or null when it may (the top of this file
// says why): `meta` is the state's stamp, `want` what this run needs of it (the label of the section
// before the start, the hash of the test up to its end, this run's SECTION_CODE, and with carried
// states the plan's base and the commit the states were saved at).
export function stateRefusal(meta, want) {
  if (meta.label !== want.label) return `the state there was saved after "${meta.label}"`;
  if (want.carried) {
    if (!want.statesCommit || want.planBase !== want.statesCommit) {
      return `the plan did not measure the change from the commit the states were saved at (${want.planBase} against ${want.statesCommit})`;
    }
    const engine = (words) => String(words).split(' ').slice(1).join(' ');
    if (engine(meta.code) !== engine(want.code)) return `it was saved on another engine (${meta.code}; this run is ${want.code})`;
  } else if (meta.code !== want.code) {
    return `it was saved from other code (${meta.code}; this run is ${want.code})`;
  }
  // A targeted plan (select.mjs, TARGETED_STACK) starts a stretch on main's state though a section
  // before it changed since: it chose every section the change reaches, so the section before the
  // start is unchanged, and the prelude unchanged (a change to it runs every section, from the seed).
  if (meta.testHash !== want.testHash && !(want.carried && want.targeted)) return 'the test up to and including that section has changed since it was saved';
  return null;
}

function listSections(sections) {
  return sections.map((s, i) => `   ${String(i).padStart(2)}  ${s.label}`).join('\n');
}

function choose(sections, wanted) {
  if (/^#\d+$/.test(wanted)) {
    const found = sections[Number(wanted.slice(1))];
    if (!found) fail(`START_AT ${wanted}: there is no such section. The sections are:\n${listSections(sections)}`);
    return found.index;
  }
  const lower = wanted.toLowerCase();
  const exact = sections.filter((s) => s.label.toLowerCase() === lower);
  const found = exact.length ? exact : sections.filter((s) => s.label.toLowerCase().includes(lower));
  if (found.length === 1) return found[0].index;
  const words = found.length ? 'matches several sections, name one more closely (or use #<number>)' : 'matches no section';
  fail(`START_AT "${wanted}" ${words}. The sections are:\n${listSections(found.length ? found : sections)}`);
}

// Runs the test whose parts are in `here` (helpers.mjs and sections/; by default this file's folder).
export async function runSections(here = path.dirname(fileURLToPath(import.meta.url))) {
  const { text: source, parts, helpers } = fromDisk(here);
  const body = parse(source, { ecmaVersion: 'latest', sourceType: 'module' }).body;

  // Headings cut the test into sections; the last heading is the closing line, not a section.
  const marks = [];
  body.forEach((node, at) => {
    const label = heading(node);
    if (label !== null) marks.push({ at, label, start: node.start });
  });
  const closing = marks.at(-1);
  if (!closing || !closing.label.startsWith('The browser checks passed')) fail('the test has lost its closing line');
  // The browser's close, right above the closing line, goes with it: the last section ends before it.
  const closeNode = body[closing.at - 1];
  if (closeNode && isBrowserClose(closeNode)) {
    closing.at -= 1;
    closing.start = closeNode.start;
  }
  // What a saved state is stamped with: the helpers, and the sections up to `end` in the module.
  const stamp = (end) => sha(helpers + source.slice(0, end));
  const sections = marks.slice(0, -1).map((m, index) => ({
    index,
    label: m.label,
    start: m.start,
    end: marks[index + 1].start,
    nodes: body.slice(m.at, marks[index + 1].at),
  }));

  const wanted = process.env.START_AT;
  if (wanted === '?') {
    console.log(`The sections of the test (START_AT=<words of the label> or START_AT=#<number>):\n${listSections(sections)}`);
    return;
  }
  const first = wanted ? choose(sections, wanted) : 0;
  const stop = wanted && !process.env.ONLY && process.env.STOP_AT ? choose(sections, process.env.STOP_AT) : null;
  if (stop !== null && stop < first) fail(`STOP_AT "${process.env.STOP_AT}" comes before START_AT "${wanted}"`);
  const last = wanted && process.env.ONLY ? first : (stop ?? sections.length - 1);
  const saveTo = process.env.SECTION_STATES;
  const saving = Boolean(process.env.SAVE_SECTIONS);
  if ((saving || wanted) && !saveTo) fail('the runner did not say where the states are kept (SECTION_STATES)');
  const code = process.env.SECTION_CODE || 'unknown';

  // The state to start from, and whether it is the right one.
  if (process.env.SECTIONS_PLAN && first === 0) {
    note('STATE none');
    return;
  }
  let kept = {};
  let pageViews = {};
  if (first > 0) {
    const before = sections[first - 1];
    const folder = path.join(saveTo, stateName(before.label));
    const metaFile = path.join(folder, 'meta.json');
    const say = (why) =>
      fail(
        `START_AT "${sections[first].label}" needs the state saved after "${before.label}", ${why}. ` +
          'Run the whole test once with SAVE_SECTIONS set to save the states (a full run is the only way to make them).',
      );
    if (!fs.existsSync(metaFile)) say(`and there is none in ${saveTo}`);
    const meta = JSON.parse(fs.readFileSync(metaFile, 'utf8'));
    const why = stateRefusal(meta, {
      label: before.label,
      testHash: stamp(before.end),
      code,
      carried: Boolean(process.env.SECTION_STATES_CARRIED),
      targeted: Boolean(process.env.SECTION_STATES_TARGETED),
      planBase: process.env.PLAN_BASE,
      statesCommit: process.env.STATES_COMMIT,
    });
    if (why) say(`but ${why}`);
    kept = JSON.parse(fs.readFileSync(path.join(folder, 'vars.json'), 'utf8'));
    const pagesFile = path.join(folder, 'pages.json');
    if (!fs.existsSync(pagesFile)) say("but it was saved before the pages' open views were kept with it");
    pageViews = JSON.parse(fs.readFileSync(pagesFile, 'utf8'));
    // The runner restores the state into the empty stores and starts the server (it asks here
    // first, with SECTIONS_PLAN, so a refusal comes before anything is built or started).
    if (process.env.SECTIONS_PLAN) {
      note(`STATE ${stateName(before.label)} ${before.label}`);
      return;
    }
    if (!process.env.SECTIONS_RESTORED) fail('the runner did not restore the state first (SECTIONS_RESTORED)');
  } else if (saving) {
    fs.mkdirSync(saveTo, { recursive: true });
    // A whole run from the seed makes every state anew, so it clears the old ones first. A targeted
    // run (SECTION_STATES_TARGETED) runs its stretches one after another on one folder of states, and
    // a stretch from the seed must leave the states the later stretches start on: it overwrites only
    // those it saves itself (main's run 47810105465: its first stretch, from the seed, emptied the
    // folder, and the second found no state after "Formulas, on the page").
    if (!process.env.SECTION_STATES_TARGETED)
      for (const old of fs.readdirSync(saveTo)) if (/^s(\d\d|-[0-9a-f]{12})$/.test(old)) fs.rmSync(path.join(saveTo, old), { recursive: true });
  }
  if (saving && !process.env.STACK_SAVE) fail('STACK_SAVE is not set');

  // What a later section may use from the ones before the start: a name that a kept section
  // declared, and that the sections to run mention, themselves or through a function kept from a
  // section before the start, followed through the functions it names in turn (run 48956149065: a
  // stretch from "Levels, on the page" used Anna's page only through asAnna, a function of "Types
  // and parameters, on the page", and Anna was never signed in).
  const nameIn = (text, name) => new RegExp(`(?<![\\w$.])${name.replace(/\$/g, '\\$')}(?![\\w$])`).test(text);
  const keptFunctions = new Map();
  for (const s of sections.slice(0, first)) {
    for (const node of s.nodes) {
      if ((node.type === 'FunctionDeclaration' || node.type === 'ClassDeclaration') && node.id) {
        keptFunctions.set(node.id.name, source.slice(node.start, node.end));
      } else if (node.type === 'VariableDeclaration') {
        for (const d of node.declarations) if (isFunction(d.init)) for (const name of bindings(d.id)) keptFunctions.set(name, source.slice(d.start, d.end));
      }
    }
  }
  let runText = sections.slice(first, last + 1).map((s) => source.slice(s.start, s.end)).join('\n');
  for (let grew = true; grew; ) {
    grew = false;
    for (const [name, text] of keptFunctions) {
      if (!nameIn(runText, name)) continue;
      runText += `\n${text}`;
      keptFunctions.delete(name);
      grew = true;
    }
  }
  const mentioned = (name) => nameIn(runText, name);

  // The signed-in pages the sections to run can use, which the cut-down sections keep.
  const keptPages = [];
  // A section before the start, cut down to what later sections stand on.
  const cutDown = (section) => {
    let out = '';
    let at = section.start;
    for (const node of section.nodes) {
      out += keepLines(source.slice(at, node.start));
      const text = source.slice(node.start, node.end);
      at = node.end;
      let kept = '';
      if (node.type === 'FunctionDeclaration' || node.type === 'ClassDeclaration') kept = text;
      else if (node.type === 'VariableDeclaration') {
        const parts = [];
        for (const d of node.declarations) {
          const own = source.slice(d.start, d.end);
          if (isSignIn(d.init) && bindings(d.id).every(mentioned)) keptPages.push(...bindings(d.id));
          if (isFunction(d.init) || (isSignIn(d.init) && bindings(d.id).every(mentioned))) kept += `${node.kind} ${own};`;
          else for (const name of bindings(d.id)) parts.push(`${name} = __sections.kept[${JSON.stringify(name)}]`);
        }
        if (parts.length) kept += `let ${parts.join(', ')};`;
      }
      out += kept + keepLines(text, Math.max(0, lines(text) - lines(kept)));
    }
    return out + keepLines(source.slice(at, section.end));
  };

  // The names a section leaves, for a state: every top-level value declared so far that is not a function.
  const declared = (upTo) => {
    const names = [];
    for (const s of sections.slice(0, upTo + 1)) {
      for (const node of s.nodes) {
        if (node.type !== 'VariableDeclaration') continue;
        for (const d of node.declarations) if (!isFunction(d.init)) names.push(...bindings(d.id));
      }
    }
    return [...new Set(names)];
  };

  // The pages signed in so far, for a state: every top-level name bound to a sign-in.
  const signedIn = (upTo) => {
    const names = [];
    for (const s of sections.slice(0, upTo + 1)) {
      for (const node of s.nodes) {
        if (node.type !== 'VariableDeclaration') continue;
        for (const d of node.declarations) if (isSignIn(d.init)) names.push(...bindings(d.id));
      }
    }
    return [...new Set(names)];
  };

  let text = source.slice(0, sections[0].start);
  for (const s of sections) {
    if (s.index === first && first > 0) text += `await __sections.reopen({ ${keptPages.join(', ')} });`;
    if (s.index < first) text += cutDown(s);
    else if (s.index <= last) text += source.slice(s.start, s.end);
    else text += keepLines(source.slice(s.start, s.end));
    if (s.index >= first && s.index <= last) {
      text += `await __sections.end(${s.index}, ${JSON.stringify(s.label)}, () => ({ ${declared(s.index).join(', ')} }), () => ({ ${signedIn(s.index).join(', ')} }));`;
    }
  }
  text += source.slice(closing.start);

  let clock = Date.now();
  // The section running now, named when the run fails (in the workflow, as an error on the job).
  let running = sections[first].label;
  // Where it failed, in a section's own file, when the failure's stack says.
  let failedAt = null;
  globalThis.__sections = {
    kept,
    // Opens on each kept page the view it showed when the state was saved (see the top of this file).
    async reopen(pages) {
      for (const [name, page] of Object.entries(pages)) {
        const shows = pageViews[name];
        if (!shows) continue;
        if (shows.openView) {
          const leaf = `#browser [data-act="stackview"][data-a="${shows.openView}"]`;
          await page.waitForSelector(leaf);
          await page.click(leaf);
          await page.waitForFunction((id) => window.spare.openView === id && window.spare.drawn?.view === id, shows.openView);
        } else if (shows.screen === 'plan' && ['l1', 'l2'].includes(shows.view)) {
          await page.click(`#browser [data-act="view"][data-a="${shows.view}"]`);
        } else if (shows.screen === '3d') {
          await page.click('#browser [data-act="go"][data-a="3d"]');
        }
      }
      note(`      -- each page shows the view it showed when the state was saved: ${JSON.stringify(pageViews)}`);
    },
    async end(index, label, values, pages) {
      const took = ((Date.now() - clock) / 1000).toFixed(1);
      console.log(`      -- section "${label}" took ${took} s`);
      if (saving) {
        const name = stateName(label);
        const folder = path.join(saveTo, name);
        fs.rmSync(folder, { recursive: true, force: true });
        fs.mkdirSync(folder, { recursive: true });
        const vars = {};
        for (const [k, v] of Object.entries(values())) {
          const keep = plain(v);
          if (keep) vars[k] = keep.value;
        }
        fs.writeFileSync(path.join(folder, 'vars.json'), JSON.stringify(vars));
        const shown = {};
        for (const [who, page] of Object.entries(pages())) {
          // A page a started run never opened (signed in before the start, and used by no section
          // it runs) is undefined here; one closed since shows nothing.
          if (!page || page.isClosed()) continue;
          shown[who] = await page.evaluate(() => ({ openView: window.spare.openView, screen: S.screen, view: S.view }));
        }
        fs.writeFileSync(path.join(folder, 'pages.json'), JSON.stringify(shown));
        execSync(`${process.env.STACK_SAVE} ${name}`, { stdio: 'inherit' });
        const meta = { index, label, code, testHash: stamp(sections[index].end), savedAt: new Date().toISOString() };
        fs.writeFileSync(path.join(folder, 'meta.json'), JSON.stringify(meta, null, 1));
      }
      clock = Date.now();
      running = sections[index + 1]?.label ?? 'the closing line';
    },
  };
  // Beside the test, so Node finds the same modules (helpers.mjs, and the packages). Its lines are
  // those of the module parts.mjs makes, so a place in it maps to a section's file and line.
  const copy = path.join(here, 'two_browsers.sections.mjs');
  // The test's folder from the repository's root, for an error GitHub shows on the file's line.
  const folder = path.relative(path.resolve(here, '../../../../..'), here).split(path.sep).join('/');
  // Removed on every way out: a page error in signIn ends the process with process.exit(1), which
  // skips a `finally`, and a stopped run (Ctrl-C, a kill) is turned into an exit here too.
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => process.exit(1));
  process.on('exit', (code) => {
    fs.rmSync(copy, { force: true });
    note(`-- the test ended with code ${code}`);
    if (code === 0) return;
    const place = failedAt ? `, at ${failedAt.file}:${failedAt.line}` : '';
    note(`-- it failed in the section "${running}"${place}`);
    if (process.env.GITHUB_ACTIONS) {
      const file = failedAt ? ` file=${folder}/${failedAt.file},line=${failedAt.line},` : ' ';
      note(`::error${file}title=Browser section failed::The run failed in the section "${running}"${place}`);
    }
  });
  fs.writeFileSync(copy, text);
  try {
    await import(pathToFileURL(copy).href);
  } catch (error) {
    if (typeof error?.stack === 'string') {
      error.stack = mapStack(error.stack, path.basename(copy), parts);
      const at = error.stack.match(/(?:^|[\s(])(sections\/[^\s:()]+\.mjs):(\d+)/m);
      if (at) failedAt = { file: at[1], line: Number(at[2]) };
    }
    throw error;
  } finally {
    fs.rmSync(copy, { force: true });
  }
}
