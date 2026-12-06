// The two-browser test's parts, and the one module they make when it runs.
//
// The test is helpers.mjs, the helpers every section shares, and one file a section in sections/.
// two_browsers.mjs runs the sections in the order of their files' names as ONE module (sections.mjs
// writes it beside them and runs it), so they share one scope as when the test was one file: a
// section uses what a section before it declared. That module is: a line importing every name
// helpers.mjs exports, then each section's file as it is, then the closing lines (CLOSING).
//
// A section's file (FILE) is named by a key that orders it (four digits, then letters for one put
// between two whose numbers leave no room) and words from its label. Its text starts with its
// heading, console.log('\n<label>'), with nothing above it, and runs to its end; its "// Covers:"
// lines are right under the heading (select.mjs reads them). It imports nothing and exports
// nothing: it runs in the shared scope. A new section is a new file there, and nothing else is
// edited to add it: split.mjs --move puts one from a branch's old single-file test there.
//
// Packages: acorn (MIT) reads the files; package.json pins it.
import fs from 'node:fs';
import path from 'node:path';
import { parse } from 'acorn';

export const HELPERS = 'helpers.mjs';
export const SECTIONS_DIR = 'sections';
// A section's file name: its key (four digits, and letters for one put between two) and words.
export const FILE = /^(\d{4}[a-z]*)-[a-z0-9]+(?:-[a-z0-9]+)*\.mjs$/;
// After the last section: the browser closed, then the closing line, which the runners look for.
export const CLOSING = "await browser.close();\nconsole.log('\\nThe browser checks passed.');\n";

const read = (text) => parse(text, { ecmaVersion: 'latest', sourceType: 'module' });
export const lines = (text) => (text.match(/\n/g) || []).length;

const isLog = (node) =>
  node.type === 'ExpressionStatement' &&
  node.expression.type === 'CallExpression' &&
  node.expression.callee.type === 'MemberExpression' &&
  node.expression.callee.object.name === 'console' &&
  node.expression.callee.property.name === 'log';

// The heading's words when this statement is a heading, else null.
export function heading(node) {
  if (!isLog(node)) return null;
  const first = node.expression.arguments[0];
  let text = null;
  if (first?.type === 'Literal' && typeof first.value === 'string') text = first.value;
  if (first?.type === 'TemplateLiteral' && first.expressions.length === 0) text = first.quasis[0].value.cooked;
  return text !== null && text.startsWith('\n') ? text.trim() : null;
}

// The names a module exports (export { a, b }, export const, export function, export class).
export function exportsOf(text) {
  const names = [];
  for (const node of read(text).body) {
    if (node.type !== 'ExportNamedDeclaration') continue;
    if (node.source) throw new Error('FAILED: helpers.mjs re-exports from another module; export only its own names');
    for (const s of node.specifiers) names.push(s.exported.name ?? s.exported.value);
    const d = node.declaration;
    if (d?.id) names.push(d.id.name);
    if (d?.type === 'VariableDeclaration') for (const v of d.declarations) if (v.id.type === 'Identifier') names.push(v.id.name);
  }
  return names;
}

// The first line of the module: every name helpers.mjs exports, into the sections' scope.
export const header = (helpersText) => `import { ${exportsOf(helpersText).join(', ')} } from './${HELPERS}';\n`;

// A section's label, from its file's name and text, or a failure saying what is wrong with it.
export function sectionLabel(name, text) {
  const say = (why) => {
    throw new Error(`FAILED: ${SECTIONS_DIR}/${name} ${why}`);
  };
  if (!FILE.test(name)) say(`is not named as a section's file is: four digits (and letters), a dash, words in lower case, .mjs (${FILE})`);
  if (!text.endsWith('\n')) say('does not end with a new line');
  let body;
  try {
    body = read(text).body;
  } catch (error) {
    say(`does not read as JavaScript: ${error.message}`);
  }
  const label = body.length ? heading(body[0]) : null;
  if (label === null || body[0].start !== 0) say("does not start with its heading, console.log('\\n<label>'), on its first line");
  const more = body.slice(1).find((node) => heading(node) !== null);
  if (more) say(`holds a second heading, "${heading(more)}": one section a file`);
  if (body.some((node) => /^(Import|Export)/.test(node.type))) say('imports or exports: a section runs in the shared scope (helpers.mjs is where shared helpers go)');
  if (label.startsWith('The browser checks passed')) say('is the closing line, which the runner adds');
  return label;
}

// The section files of a folder's listing, in the order they run. Anything else in the folder (a
// file that is not .mjs, or a file in a folder under it) would never run, so it is refused in words.
export function sectionFiles(names) {
  const stray = names.find((n) => !n.endsWith('.mjs') || n.includes('/') || n.includes('\\'));
  if (stray !== undefined) {
    throw new Error(`FAILED: ${SECTIONS_DIR}/${stray} is not a section's file: ${SECTIONS_DIR}/ holds only files named as a section's file is (${FILE}), one section each, and no folders; a file that is not one never runs`);
  }
  return [...names].sort();
}

// The module the test runs: { text, header, helpers, parts: [{ file, label, line, lines }] } (`helpers` is
// helpers.mjs's text, which a saved state's stamp covers as it does the sections) where `line` is
// the first line of the part in the text (counted from 1) and `lines` its count. `files` are
// [{ name, text }] in the order they run.
export function assemble(helpersText, files) {
  const top = header(helpersText);
  let text = top;
  let line = lines(top) + 1;
  const parts = [];
  const seen = new Map();
  for (const { name, text: own } of files) {
    const label = sectionLabel(name, own);
    if (seen.has(label)) throw new Error(`FAILED: ${SECTIONS_DIR}/${name} and ${SECTIONS_DIR}/${seen.get(label)} have one label, "${label}": a state is named after its label`);
    seen.set(label, name);
    parts.push({ file: `${SECTIONS_DIR}/${name}`, label, line, lines: lines(own) });
    text += own;
    line += lines(own);
  }
  return { text: text + CLOSING, header: top, helpers: helpersText, parts };
}

// The test as it is in `dir` (the folder of this file).
export function fromDisk(dir) {
  const folder = path.join(dir, SECTIONS_DIR);
  const names = sectionFiles(fs.readdirSync(folder));
  return assemble(
    fs.readFileSync(path.join(dir, HELPERS), 'utf8'),
    names.map((name) => ({ name, text: fs.readFileSync(path.join(folder, name), 'utf8') })),
  );
}

// Where a line of the module is: { file, line } in a section's file, or null (the header or the
// closing lines).
export function where(parts, line) {
  const part = parts.find((p) => line >= p.line && line < p.line + p.lines);
  return part ? { file: part.file, label: part.label, line: line - part.line + 1 } : null;
}

// A stack with each place in the module (`moduleName`, the file it was written to) named by the
// section's file and its own line, `prefix` before the file (the folder it is in).
export function mapStack(stack, moduleName, parts, prefix = '') {
  const escaped = moduleName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return String(stack).replace(new RegExp(`(?:file://)?[^\\s()]*${escaped}:(\\d+)(?::(\\d+))?`, 'g'), (whole, at, column) => {
    const found = where(parts, Number(at));
    return found ? `${prefix}${found.file}:${found.line}${column ? `:${column}` : ''}` : whole;
  });
}
