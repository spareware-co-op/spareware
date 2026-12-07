// Which sections of the two-browser test a change runs, for the workflow (construct-server.yml's
// job `sections-plan`).
//
//   node select.mjs --base <commit> --changed <file> --metadata <file> [--states <folder>] [--targeted]
//   node select.mjs --every
//   node select.mjs --state-names
//   node select.mjs --write-metadata <file>
//     --base            the commit the change is measured from: the one the saved states were made at
//     --changed         a file of the paths the change touches, from the repository's root, one a line
//     --metadata        `cargo metadata --no-deps --format-version 1` of each Rust workspace the
//                       server is built from (MANIFESTS), one a line: the crates, and what each
//                       depends on (--write-metadata writes it)
//     --states          the folder of saved states the run starts from (sections.mjs names them)
//     --targeted        a pull request's plan: each stretch of the chosen sections alone, on the
//                       state main saved before it (jobs)
//     --every           every section, from the seed (the states made anew)
//     --state-names     the names of every state the test can start from now, one a line (the
//                       states of sections no longer in the test are pruned by these)
//     --write-metadata  run cargo metadata on each of MANIFESTS, into that file
// It prints the jobs as JSON, at most one (targeted, one a stretch of chosen sections, each with its
// last section as `stop`): [{ start, first, sections, state }], a run from the
// section `start` (on the state saved after the section before it, named `state`, or on the seed,
// null) to the end of the test, where `first` is the first section the change reaches. On stderr it
// says why each section was chosen.
//
// A section is chosen when the change
//   - changes its own text (its file in sections/, from its heading to its end), or it is new, or
//     the section before it is another than it was (one was added, removed or moved), or
//   - changes a top-level name the section uses (a helper declared in another section, in the test
//     before or after the change, or a helper that calls one, at any depth), or
//   - touches a path its "// Covers:" lines name, or a Rust crate that path is in, or a crate that
//     depends on that one (from cargo metadata), or a file a crate compiles in (include_str! or
//     include_bytes!), counted as a change to that crate, or
//   - touches a page module that a module its Covers lines name imports, at any depth (moduleImports
//     says which imports count).
// Every section is chosen when the change touches the stack, STACK below, which every section runs
// on (the test's runners, what starts the server and makes its first data, the workflow, the
// server's start-up and routing, the command layer's shared files, the store and its sync, and the
// page's core), or a page module a STACK module imports (as the frame imports the 3D view), or a
// path the workflow runs for that no Covers line reaches: code no section claims runs every
// section, never none. A crate's reach stops at the crates of the stack (those holding a STACK
// path, the server's among them), so a crate is not every section because the server is built
// from it (A223). A change made only of one tool's lines in the command layer's list (cloud/mod.rs)
// is that tool's module's change, unless the tool guards other commands (toolLinesOf). Words and
// tests (NO_SECTION) run none.
//
// The chosen sections run in one process, from the first of them to the end of the test, so what a
// section changes reaches every section after it; a pull request's targeted plan runs each stretch
// of them alone, on the state main saved before it (jobs). A run could stop early once a section
// hands on the same state as the saved one; that needs the server's rows compared with ids and
// times made alike, which is not done, so a push's run always goes on to the end.
//
// Packages: acorn (MIT) reads the test; es-module-lexer (MIT) reads the page modules' imports; yaml
// (ISC) reads the workflow's paths; picomatch (MIT) matches them. All pinned in package.json.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'acorn';
import { init as lexerReady, parse as parseModule } from 'es-module-lexer';
import picomatch from 'picomatch';
import YAML from 'yaml';
import { HELPERS, SECTIONS_DIR, assemble, fromDisk, sectionFiles } from './parts.mjs';
import { heading, stateName } from './sections.mjs';

await lexerReady();

export const CONSTRUCT = 'projects/spare-construct/';
// The test's runner; the test itself is helpers.mjs and the files in SECTIONS (parts.mjs).
export const TEST = `${CONSTRUCT}server/tests/browser/two_browsers.mjs`;
export const SECTIONS = `${CONSTRUCT}server/tests/browser/${SECTIONS_DIR}/`;
export const WORKFLOW = '.github/workflows/construct-server.yml';
// The Rust workspaces the server, its examples and the kernel's browser package are built from, the
// repository's root workspace first (cratesFromMetadata takes its folder as the repository's).
export const MANIFESTS = [
  'Cargo.toml',
  `${CONSTRUCT}server/Cargo.toml`,
  'projects/kit/services/Cargo.toml',
  `${CONSTRUCT}server/shapes-kernel/Cargo.toml`,
  'projects/engines/geometry/geom-solidcore/Cargo.toml',
];
// The crates the sections' programs are built from: the server (and its examples), the kernel's
// package for the browser, and the page's own package.
export const BUILT = [`${CONSTRUCT}server/`, `${CONSTRUCT}server/shapes-kernel/`, `${CONSTRUCT}crates/construct-wasm/`];
// Where the page's modules are, from the repository's root: the page, the demo, the shared ribbon.
export const MODULE_ROOTS = [`${CONSTRUCT}app/`, `${CONSTRUCT}demo/`, 'design/'];
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../../..');

// The test as one module (parts.mjs assemble), as it is in this folder now.
export const testText = () => fromDisk(here).text;

// The test as one module at a commit: from its helpers.mjs and sections there, or, at a commit from
// before the test was split, its one file; null when it is at neither.
export function testTextAt(commit) {
  const show = (file) => execFileSync('git', ['show', `${commit}:${file}`], { cwd: root, encoding: 'utf8', maxBuffer: 64 << 20 });
  const listed = execFileSync('git', ['ls-tree', '-r', '--name-only', commit, '--', SECTIONS], { cwd: root, encoding: 'utf8' })
    .split('\n')
    .filter(Boolean);
  if (listed.length) {
    const names = sectionFiles(listed.map((f) => f.slice(SECTIONS.length)));
    return assemble(
      show(`${CONSTRUCT}server/tests/browser/${HELPERS}`),
      names.map((name) => ({ name, text: show(`${SECTIONS}${name}`) })),
    ).text;
  }
  try {
    return show(TEST);
  } catch {
    return null;
  }
}

// Every section runs on these, whatever it does, so a change to one runs every section (A223, its
// note notes/A223-each-crate-runs-its-sections.md). Paths as a Covers line writes them (from
// projects/spare-construct/; a leading '/' is from the repository's root; a trailing '/' is a
// folder). A crate that holds one of these is a crate of the stack: a change elsewhere in it runs
// the sections whose Covers lines name it, and a change to a crate it depends on is followed no
// further than it (`choose`). What makes and draws elements (the records, the regeneration, the
// shapes) is not here: a change there runs the sections that name it, and code no section names
// runs every section, never none.
export const STACK = [
  // the test's runners and packages (its prelude is read from the test itself), what starts the
  // stack for it, the data it starts from, and the workflow that runs it
  'server/tests/browser/',
  'server/scripts/',
  'server/config/',
  'server/src/seed.rs',
  'server/examples/',
  'server/build.rs',
  '/.github/workflows/construct-server.yml',
  // the server's start-up, settings, store, routing, sign-in and live channel
  'server/src/main.rs',
  'server/src/lib.rs',
  'server/src/http.rs',
  'server/src/service.rs',
  'server/src/settings.rs',
  'server/src/store.rs',
  'server/src/ws.rs',
  'server/src/directory.rs',
  'server/src/local_accounts.rs',
  'server/src/geometry.rs',
  'server/Cargo.toml',
  'server/Cargo.lock',
  'server/shapes-kernel/',
  // the command layer every edit passes through: its tool list and contract, the orderer, the
  // transaction, access, and its wire types (cloud/mod.rs's own lines for one tool are that tool's:
  // toolLinesOf)
  'crates/construct-api/src/lib.rs',
  'crates/construct-api/src/error.rs',
  'crates/construct-api/src/schema.rs',
  'crates/construct-api/src/transport/',
  'crates/construct-api/src/cloud/mod.rs',
  'crates/construct-api/src/cloud/tool.rs',
  'crates/construct-api/src/cloud/commands.rs',
  'crates/construct-api/src/cloud/transaction.rs',
  'crates/construct-api/src/cloud/access.rs',
  'crates/construct-api/src/cloud/directory.rs',
  'crates/construct-transport/',
  // the store, the edit log and its sync
  '/projects/kit/crates/kit-core/',
  '/projects/kit/crates/kit-ops/',
  '/projects/kit/crates/kit-store/',
  '/projects/kit/crates/kit-sync/',
  '/projects/kit/services/',
  '/Cargo.lock',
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
];
// At most this many runs of one engine in a targeted plan: past it, the two nearest stretches are
// joined (with the sections between them), so a wide change costs a few long runs, not many builds.
export const MAX_RUNS = 6;

// Words for people, and tests that build nothing the server or the page runs: a change to these
// alone runs no section. Globs from the repository's root. The plan's own tests (*.test.mjs here)
// are here: a change to them is run by the plan job, which runs them first. So is the plan of the
// Rust tests (rust_targets.mjs), which no section runs: the job `rust-plan` runs its tests.
export const NO_SECTION = [
  '**/*.md',
  'projects/spare-construct/notes/**',
  'projects/**/tests/*.rs',
  'projects/**/tests/**/*.rs',
  'projects/**/benches/**',
  `${CONSTRUCT}server/tests/browser/*.test.mjs`,
  `${CONSTRUCT}server/tests/browser/rust_targets.mjs`,
  // The script that cut the test into its files (and moves a branch's sections): no run uses it,
  // and the plan job runs its tests (split.test.mjs).
  `${CONSTRUCT}server/tests/browser/split.mjs`,
  // The plan's own code (this file, and states.mjs, which chooses and keeps the saved states): the
  // plan job runs their tests before it plans, and a fault in them fails the plan, not a section.
  `${CONSTRUCT}server/tests/browser/select.mjs`,
  `${CONSTRUCT}server/tests/browser/states.mjs`,
];

const fromRoot = (p) => (p.startsWith('/') ? p.slice(1) : `${CONSTRUCT}${p}`);
const under = (file, at) => (at.endsWith('/') ? file.startsWith(at) : file === at);
const touches = (changed, p) => under(changed, fromRoot(p));
// Whether a path written as a Covers or STACK line holds anything of a crate's folder.
const reaches = (p, crateDir) => {
  const at = fromRoot(p);
  return at.endsWith('/') ? crateDir.startsWith(at) || at.startsWith(crateDir) : at.startsWith(crateDir);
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

// The Covers paths that name nothing in the repository (a file moved or renamed since).
export function missingCovers(sections, exists) {
  const missing = [];
  for (const s of sections) for (const p of s.covers) if (!exists(fromRoot(p))) missing.push(`${s.label}: ${p}`);
  return missing;
}

// The crates of `cargo metadata --no-deps` (one workspace's a line, the repository's root workspace
// first), as [{ name, dir, deps: [dir] }] with folders from the repository's root: the crates a crate
// builds with (its dependencies with a path, its build-dependencies too, not its dev-dependencies).
// With `dev` (for the Rust tests' plan, rust_targets.mjs), each also has devDeps (the crates its
// tests build with: its dev-dependencies with a path), buildScript (its build script's file, or
// null), edges (each dependency with a path, of any kind, as { dir, name: the name the crate calls
// it by, kind, features: the features it asks for, defaults: whether it asks for the default ones,
// optional: whether it is an optional dependency })
// and features (its own [features] table).
export function cratesFromMetadata(lines, { dev = false } = {}) {
  const metas = lines.filter((l) => l.trim()).map((l) => JSON.parse(l));
  if (!metas.length) throw new Error('FAILED: no cargo metadata');
  const base = metas[0].workspace_root.split(path.sep).join('/').replace(/\/?$/, '/');
  const relFile = (p) => {
    const at = p.split(path.sep).join('/');
    if (!at.startsWith(base)) throw new Error(`FAILED: ${at} is outside the repository (${base})`);
    return at.slice(base.length);
  };
  const rel = (p) => relFile(p).replace(/\/?$/, '/');
  const crates = new Map();
  for (const meta of metas) {
    for (const p of meta.packages) {
      const dir = rel(path.posix.dirname(p.manifest_path.split(path.sep).join('/')));
      const deps = [...new Set(p.dependencies.filter((d) => d.path && d.kind !== 'dev').map((d) => rel(d.path)))];
      const crate = { name: p.name, dir, deps };
      if (dev) {
        crate.devDeps = [...new Set(p.dependencies.filter((d) => d.path && d.kind === 'dev').map((d) => rel(d.path)))];
        const build = (p.targets ?? []).find((t) => t.kind.includes('custom-build'));
        crate.buildScript = build ? relFile(build.src_path) : null;
        crate.edges = p.dependencies
          .filter((d) => d.path)
          .map((d) => ({
            dir: rel(d.path),
            name: d.rename ?? d.name,
            kind: d.kind ?? 'normal',
            features: d.features ?? [],
            defaults: d.uses_default_features !== false,
            optional: d.optional === true,
          }));
        crate.features = p.features ?? {};
      }
      crates.set(dir, crate);
    }
  }
  return [...crates.values()];
}

// The files each crate compiles in from outside its own .rs files (include_str! and include_bytes!
// with a path written out), as { file: [crate folder] }, from the repository's root. Tests and
// benches are left out, as they build nothing the server runs; with `tests` (for the Rust tests'
// plan, rust_targets.mjs) they are read too.
export function includedFiles(crates, list, readText, { tests = false } = {}) {
  const found = {};
  const macro = /include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)/g;
  for (const c of crates) {
    for (const file of list(c.dir)) {
      if (!file.endsWith('.rs') || (!tests && /\/(tests|benches)\//.test(file.slice(c.dir.length - 1)))) continue;
      for (const m of readText(file).matchAll(macro)) {
        const target = path.posix.normalize(path.posix.join(path.posix.dirname(file), m[1]));
        (found[target] ??= []).includes(c.dir) || found[target].push(c.dir);
      }
    }
  }
  return found;
}

// The crates a change to `file` reaches: the crate it is in (the deepest crate folder holding it),
// the crates that compile it in, and every crate that depends on any of those, at any depth.
export function cratesReached(file, crates, included = {}) {
  return dependents(holdingCrates(file, crates, included), crates);
}

// The crate folders a file is part of: the crate whose folder holds it (the deepest), and each crate
// that compiles it in.
export function holdingCrates(file, crates, included = {}) {
  const start = new Set(included[file] ?? []);
  const holding = crates.filter((c) => file.startsWith(c.dir)).sort((a, b) => b.dir.length - a.dir.length)[0];
  if (holding) start.add(holding.dir);
  return start;
}

// The crate folders `start` and every crate that depends on one of them (a dependency or a
// build-dependency), at any depth, in the order reached: a crate comes after one it depends on.
// With `stopAt` (a set of crate folders), a crate in it is not reached, nor anything only through it.
export function dependents(start, crates, stopAt = new Set()) {
  const reached = new Set(start);
  let grew = true;
  while (grew) {
    grew = false;
    for (const c of crates) {
      if (!reached.has(c.dir) && !stopAt.has(c.dir) && c.deps.some((d) => reached.has(d))) {
        reached.add(c.dir);
        grew = true;
      }
    }
  }
  return [...reached];
}

// The crates the sections' programs are built from (BUILT, and what they build with, at any depth),
// and any such crate the metadata does not hold (a path dependency outside MANIFESTS' workspaces),
// as { dirs, unknown }.
export function builtCrates(crates) {
  const byDir = new Map(crates.map((c) => [c.dir, c]));
  const dirs = new Set();
  const unknown = new Set();
  const visit = (dir) => {
    if (dirs.has(dir) || unknown.has(dir)) return;
    const crate = byDir.get(dir);
    if (!crate) return void unknown.add(dir);
    dirs.add(dir);
    for (const d of crate.deps) visit(d);
  };
  for (const dir of BUILT) visit(dir);
  return { dirs: [...dirs].sort(), unknown: [...unknown].sort() };
}

// cargo metadata of each of MANIFESTS, one a line, as cratesFromMetadata reads it.
export function writeMetadata(file) {
  const lines = MANIFESTS.map((m) =>
    execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', path.join(root, m)], {
      encoding: 'utf8',
      maxBuffer: 256 << 20,
    }).trim(),
  );
  fs.writeFileSync(file, `${lines.join('\n')}\n`);
}

// The page modules each module brings in, as { file: [module] }, from the repository's root: a
// module whose names it imports, or re-exports, or that it loads at run time (import()), so its code
// runs when the importer's does. A bare `import './x.js'` is not followed: it only loads a module
// that registers itself (as tools/index.js loads every tool), and runs none of its code for the
// importer; the module's own sections name it. Only relative specifiers are followed (a package or a
// URL is no page module here). es-module-lexer reads the imports.
export function moduleImports(files, readText) {
  const found = {};
  for (const file of files) {
    const text = readText(file);
    let imports;
    try {
      [imports] = parseModule(text, file);
    } catch (error) {
      throw new Error(`FAILED: the imports of ${file} could not be read (${error.message})`);
    }
    const brings = new Set();
    for (const im of imports) {
      const spec = im.specifier;
      if (typeof spec !== 'string' || !/^\.\.?\//.test(spec)) continue;
      if (im.type === 'static' && !/\bfrom\s*['"]$/.test(text.slice(im.importStart, im.start))) continue;
      brings.add(path.posix.normalize(path.posix.join(path.posix.dirname(file), spec.replace(/[?#].*$/, ''))));
    }
    found[file] = [...brings];
  }
  return found;
}

// The page modules that bring in `file` (moduleImports), at any depth.
export function importersOf(file, imports) {
  const by = new Map();
  for (const [importer, list] of Object.entries(imports)) {
    for (const m of list) {
      if (!by.has(m)) by.set(m, []);
      by.get(m).push(importer);
    }
  }
  const reached = new Set();
  const queue = [file];
  while (queue.length) {
    for (const importer of by.get(queue.shift()) ?? []) {
      if (importer !== file && !reached.has(importer)) {
        reached.add(importer);
        queue.push(importer);
      }
    }
  }
  return [...reached].sort();
}

// The page modules under MODULE_ROOTS, from the repository's root (packages' own folders left out).
export function pageModules(list) {
  return MODULE_ROOTS.flatMap((dir) => list(dir)).filter((f) => /\.m?js$/.test(f) && !f.includes('/node_modules/'));
}

// The workflow's own paths (on: pull_request: paths), as one matcher: a path outside them is not
// this workflow's, and chooses nothing here.
export function workflowPaths(text) {
  const paths = YAML.parse(text)?.on?.pull_request?.paths;
  if (!Array.isArray(paths) || !paths.length) throw new Error(`FAILED: ${WORKFLOW} names no paths under on.pull_request`);
  return picomatch(paths, { dot: true });
}

// The chosen sections, each with the reasons, as a Map from its index. `context` holds the crates
// ([{ dir, deps }]), the files crates compile in ({ file: [dir] }), the page modules' imports
// ({ file: [module] }, moduleImports) and the workflow's paths (a matcher): see the header for the
// rules.
// The command layer's list of tools, whose lines for one tool are that tool's (toolLinesOf).
export const TOOL_LIST = `${CONSTRUCT}crates/construct-api/src/cloud/mod.rs`;

/**
 * The tool modules a change to the command layer's list is the change of, when every line it
 * changed (`lines`, without their + or -) is a tool's `pub mod <tool>;` or its `<tool>::<Name>,`
 * in `tools!`, and no such tool guards other commands (its module's GUARDS, read by `readText`):
 * a guard is asked before the commands it names in any section, and the list's order is the order
 * guards are asked in. Otherwise null: the change is the stack's. A module not there to read is
 * not known to guard nothing, so null too.
 */
export function toolLinesOf(lines, readText) {
  if (!Array.isArray(lines) || lines.length === 0) return null;
  const names = new Set();
  for (const line of lines) {
    const found = line.trim().match(/^pub mod (\w+);$/) ?? line.trim().match(/^(\w+)::\w+,$/);
    if (!found) return null;
    names.add(found[1]);
  }
  const modules = [];
  for (const name of names) {
    const file = `${CONSTRUCT}crates/construct-api/src/cloud/${name}.rs`;
    const text = readText?.(file);
    if (typeof text !== 'string') return null;
    if (/const GUARDS\b[^=]*=\s*&\[\s*[^\]\s]/.test(text)) return null;
    modules.push(file);
  }
  return modules;
}

export function choose(base, head, changed, context = {}) {
  const { crates = [], included = {}, imports = {}, inWorkflow = () => true, readText, changedLines = () => null } = context;
  const links = [];
  const why = new Map();
  const add = (s, words) => {
    if (!why.has(s.index)) why.set(s.index, []);
    if (!why.get(s.index).includes(words)) why.get(s.index).push(words);
  };
  const all = [];
  const noSection = picomatch(NO_SECTION, { dot: true });
  const stackCrates = new Set();
  for (const c of crates) if (STACK.some((p) => reaches(p, c.dir))) stackCrates.add(c.dir);
  // A crate's reach: the crates that hold the file and those that depend on them, followed no
  // further than a crate of the stack (STACK's words).
  const reachOf = (file) => dependents(holdingCrates(file, crates, included), crates, stackCrates).filter((d) => !stackCrates.has(d));
  const byPath = new Map();
  for (const file of changed) {
    if (file.startsWith(SECTIONS) || !inWorkflow(file) || noSection(file)) continue;
    const tools = file === TOOL_LIST ? toolLinesOf(changedLines(file), readText) : null;
    if (!tools && STACK.some((p) => touches(file, p))) {
      all.push(file);
      continue;
    }
    for (const target of tools ?? [file]) {
      const reached = reachOf(target);
      const importers = importersOf(target, imports);
      const stackImporter = importers.find((m) => STACK.some((p) => touches(m, p)));
      if (stackImporter) {
        all.push(`${target} (brought in by ${stackImporter}, which every section runs on)`);
        continue;
      }
      const claimed = head.sections.filter(
        (s) =>
          s.covers.some((p) => touches(target, p)) ||
          s.covers.some((p) => reached.some((dir) => reaches(p, dir))) ||
          s.covers.some((p) => importers.some((m) => touches(m, p))),
      );
      const named = tools ? `${file} (its lines for ${target})` : file;
      if (claimed.length) byPath.set(named, claimed);
      else all.push(`${named} (no section's Covers names it)`);
    }
  }
  if (base && base.prelude !== head.prelude) all.push(`the test's prelude (${HELPERS})`);
  if (all.length) {
    for (const s of head.sections) add(s, `every section: ${all.slice(0, 3).join(', ')}${all.length > 3 ? ', ...' : ''}`);
  }
  for (const [file, claimed] of byPath) for (const s of claimed) add(s, `it covers ${file}`);

  const was = new Map((base?.sections ?? []).map((s) => [s.label, s]));
  const before = (sections, s) => sections[sections.indexOf(s) - 1]?.label ?? null;
  // Top-level names whose declaration is new, removed or changed, in the test before or after the
  // change, and every name whose declaration uses one of those, at any depth.
  const declared = (sections) => {
    const found = new Map();
    for (const s of sections) for (const [n, t] of s.declares) found.set(n, t);
    return found;
  };
  const baseNames = declared(base?.sections ?? []);
  const headNames = declared(head.sections);
  const changedNames = new Set();
  for (const n of new Set([...baseNames.keys(), ...headNames.keys()])) if (baseNames.get(n) !== headNames.get(n)) changedNames.add(n);
  for (let grew = true; grew; ) {
    grew = false;
    for (const [n, t] of [...headNames, ...baseNames]) {
      if (!changedNames.has(n) && [...changedNames].some((m) => mentions(t, m))) {
        changedNames.add(n);
        grew = true;
      }
    }
  }
  for (const s of head.sections) {
    const old = was.get(s.label);
    if (!old) add(s, 'it is new, or its label is');
    else {
      if (old.text !== s.text) add(s, 'its text changed');
      if (before(base.sections, old) !== before(head.sections, s)) add(s, 'the section before it is another (one was added, removed or moved)');
    }
    const used = [...changedNames].filter((n) => !s.declares.has(n) && mentions(s.text, n));
    if (used.length) add(s, `it uses ${used.slice(0, 4).join(', ')}${used.length > 4 ? ', ...' : ''}, which changed`);
    // A section before it that declares one: the two run in one stretch, so the use sees the new value.
    for (const n of used) {
      const from = head.sections.find((d) => d.index < s.index && d.declares.has(n));
      if (from) links.push([from.index, s.index]);
    }
  }
  // Targeted, [declared, used]: a section that uses a name a section before it declares anew.
  why.links = links;
  return why;
}

// The one job that runs the chosen sections: from the first of them to the end of the test, started
// on the state saved after the section before it, or, when that state is not saved (a section
// added before it, or no states saved yet), from the nearest section before it whose state before
// it is saved, or from the first section, on the seed.
//
// Targeted (a pull request's plan), a run for each stretch of chosen sections, each from the first
// of its stretch (or the nearest section before it whose state before it is saved) through the last,
// `stop`; a stretch that starts where or before the one before it stops runs on from it. Past
// MAX_RUNS, the two stretches with the fewest sections between them are one run.
export function jobs(sections, chosen, saved, { targeted = false, links = [] } = {}) {
  const picked = [...chosen].sort((a, b) => a - b);
  if (!picked.length) return [];
  const hasState = (i) => i === 0 || saved(stateName(sections[i - 1].label));
  if (targeted) return stretches(sections, picked, hasState, links);
  let start = picked[0];
  while (!hasState(start)) start -= 1;
  return [
    {
      start: sections[start].label,
      first: sections[picked[0]].label,
      sections: sections.length - start,
      state: start === 0 ? null : stateName(sections[start - 1].label),
    },
  ];
}

// The stretches of `picked` (indexes, in order): each joined to the one before when its start, walked
// back to a saved state, reaches it, and every stretch between the two ends of a link joined into one.
function stretches(sections, picked, hasState, links) {
  const runs = [];
  for (const i of picked) {
    let start = i;
    while (!hasState(start)) start -= 1;
    const last = runs.at(-1);
    if (last && start <= last.stop + 1) last.stop = i;
    else runs.push({ start, first: i, stop: i });
  }
  for (const [from, to] of links) {
    const a = runs.findIndex((r) => r.start <= from && from <= r.stop);
    const b = runs.findIndex((r) => r.start <= to && to <= r.stop);
    if (a >= 0 && b > a) {
      runs[a].stop = runs[b].stop;
      runs.splice(a + 1, b - a);
    }
  }
  while (runs.length > MAX_RUNS) {
    let at = 0;
    for (let k = 1; k < runs.length - 1; k += 1) if (runs[k + 1].start - runs[k].stop < runs[at + 1].start - runs[at].stop) at = k;
    runs[at].stop = runs[at + 1].stop;
    runs.splice(at + 1, 1);
  }
  return runs.map((r) => ({
    start: sections[r.start].label,
    first: sections[r.first].label,
    stop: sections[r.stop].label,
    sections: r.stop - r.start + 1,
    state: r.start === 0 ? null : stateName(sections[r.start - 1].label),
  }));
}

// The names of the states a run can start from now: the state saved after each section but the last.
export const stateNames = (sections) => sections.slice(0, -1).map((s) => stateName(s.label));

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const arg = (name) => {
    const at = process.argv.indexOf(name);
    return at > 0 ? process.argv[at + 1] : undefined;
  };
  if (process.argv.includes('--write-metadata')) {
    writeMetadata(arg('--write-metadata'));
    process.exit(0);
  }
  const head = read(testText());
  const targeted = process.argv.includes('--targeted');
  if (process.argv.includes('--state-names')) {
    console.log(stateNames(head.sections).join('\n'));
    process.exit(0);
  }
  const noCovers = head.sections.filter((s) => s.covers.length === 0).map((s) => s.label);
  if (noCovers.length) {
    console.error(`FAILED: these sections have no "// Covers:" line under their heading: ${noCovers.join('; ')}`);
    process.exit(1);
  }
  const missing = missingCovers(head.sections, (p) => fs.existsSync(path.join(root, p)));
  if (missing.length) {
    console.error(`FAILED: these Covers paths name nothing in the repository (moved or renamed?):\n  ${missing.join('\n  ')}`);
    process.exit(1);
  }
  let chosen;
  if (process.argv.includes('--every')) {
    chosen = new Map(head.sections.map((s) => [s.index, ['every section, its state made anew']]));
  } else {
    const baseCommit = arg('--base');
    const changedFile = arg('--changed');
    const metadataFile = arg('--metadata');
    if (!baseCommit || !changedFile || !metadataFile) {
      console.error('usage: node select.mjs --base <commit> --changed <file> --metadata <file> [--states <folder>] [--targeted] | --every | --state-names');
      process.exit(2);
    }
    const baseText = testTextAt(baseCommit);
    if (baseText === null) console.error(`(the test is not at ${baseCommit}: every section is new)`);
    const crates = cratesFromMetadata(fs.readFileSync(metadataFile, 'utf8').split('\n'));
    const list = (dir) => fs.readdirSync(path.join(root, dir), { recursive: true }).map((f) => `${dir}${f.split(path.sep).join('/')}`);
    const readText = (f) => fs.readFileSync(path.join(root, f), 'utf8');
    const included = includedFiles(crates, list, readText);
    const imports = moduleImports(pageModules(list), readText);
    const inWorkflow = workflowPaths(readText(WORKFLOW));
    const changed = fs.readFileSync(changedFile, 'utf8').split('\n').map((l) => l.trim()).filter(Boolean);
    // The lines a change made to the command layer's list, read from git (toolLinesOf); null when
    // git cannot say, which runs every section.
    const changedLines = (file) => {
      try {
        const diff = execFileSync('git', ['diff', '-U0', baseCommit, '--', file], { cwd: root, encoding: 'utf8' });
        return diff
          .split('\n')
          .filter((l) => /^[+-]/.test(l) && !/^(\+\+\+|---) /.test(l))
          .map((l) => l.slice(1));
      } catch {
        return null;
      }
    };
    const readIfThere = (f) => (fs.existsSync(path.join(root, f)) ? readText(f) : null);
    chosen = choose(baseText === null ? null : read(baseText), head, changed, { crates, included, imports, inWorkflow, readText: readIfThere, changedLines });
    console.error(`${changed.length} paths changed since ${baseCommit}`);
  }
  for (const [i, words] of [...chosen].sort((a, b) => a[0] - b[0])) console.error(`  ${head.sections[i].label}: ${words.join('; ')}`);
  const states = arg('--states');
  const saved = (name) => Boolean(states) && fs.existsSync(path.join(states, name, 'meta.json'));
  const list = process.argv.includes('--every')
    ? [{ start: head.sections[0].label, first: head.sections[0].label, sections: head.sections.length, state: null }]
    : jobs(head.sections, chosen.keys(), saved, { targeted, links: chosen.links ?? [] });
  const runs = list.map((j) => `"${j.start}" ${j.stop ? `through "${j.stop}"` : 'to the end'}`).join('; ');
  console.error(`${chosen.size} of ${head.sections.length} sections chosen${list.length ? `; runs: ${runs}` : ''}`);
  console.log(JSON.stringify(list));
}
