// Reads one JavaScript test file for the test guard, with a real parser (acorn 8.15.0, MIT, the
// version the repository's browser test already pins). Run by rules/lang_js.py:
//   node --input-type=module --eval "<this file>"     the request is JSON on standard input:
//   { "source": "<the file>", "modules": "<a folder that holds node_modules/acorn>" }
// and the answer is JSON on standard output: { "units": [ ... ] }, or { "error": "<words>" }.
//
// A unit is a named test: a block `test("title", ...)`, `it(...)`, `describe(...)`, `suite(...)`
// (nested titles joined with " > "), or a section of a flat script, which starts at a heading line
// console.log('\n<label>') at the top level (the form two_browsers.mjs uses) and runs to the next.
// Its assertions are the statements that call an assertion function: check, assert (and assert.x),
// expect (and chains), ok, equal, strictEqual, deepEqual, throws and the like. An assertion is
// "guarded" when it sits under if, try, a condition or && / ||. A test block carries a mark when it is
// marked skip, todo, fixme or only anywhere in its chain (`test.skip`, `test.describe.skip`,
// `it.concurrent.only`), or is written xit / xdescribe / xtest (skipped) or fit / fdescribe / ftest
// (focused: the runner then runs only the focused ones). A call of skip, todo or fixme inside a test
// (`test.skip(cond, why)`, `t.skip()`, `this.skip()`) marks the test it is in.
import fs from 'node:fs';
import { createRequire } from 'node:module';

const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const out = (value) => fs.writeSync(1, JSON.stringify(value));
let acorn;
try {
  acorn = createRequire(input.modules.replace(/[\\/]*$/, '/') + 'x.js')('acorn');
} catch (e) {
  out({ error: `acorn is not found under ${input.modules}: ${e.message}` });
  process.exit(0);
}

const src = input.source;
let tree;
try {
  tree = acorn.parse(src, {
    ecmaVersion: 'latest',
    sourceType: 'module',
    locations: true,
    allowAwaitOutsideFunction: true,
    allowHashBang: true,
  });
} catch (e) {
  out({ error: `syntax error: ${e.message}` });
  process.exit(0);
}

const ASSERTS = new Set([
  'check', 'assert', 'expect', 'ok', 'equal', 'notEqual', 'strictEqual', 'notStrictEqual', 'deepEqual',
  'deepStrictEqual', 'notDeepStrictEqual', 'throws', 'rejects', 'doesNotThrow', 'doesNotReject', 'match',
  'doesNotMatch',
]);
const BLOCKS = new Set(['test', 'it', 'describe', 'suite', 'specify', 'xit', 'xdescribe', 'xtest', 'fit', 'fdescribe', 'ftest']);
const SKIPS = new Set(['skip', 'todo', 'fixme', 'skipIf', 'only']);
const SKIP_CALLS = new Set(['skip', 'todo', 'fixme']);
const FOCUSED = new Set(['fit', 'fdescribe', 'ftest']);
const norm = (text) => text.split(/\s+/).filter(Boolean).join(' ');

const rootName = (node) => {
  let e = node;
  for (;;) {
    if (e.type === 'AwaitExpression') e = e.argument;
    else if (e.type === 'CallExpression') e = e.callee;
    else if (e.type === 'MemberExpression') e = e.object;
    else break;
  }
  return e.type === 'Identifier' ? e.name : null;
};

const headingOf = (stmt) => {
  if (stmt.type !== 'ExpressionStatement' || stmt.expression.type !== 'CallExpression') return null;
  const callee = stmt.expression.callee;
  if (callee.type !== 'MemberExpression' || callee.object.name !== 'console' || callee.property.name !== 'log') return null;
  const arg = stmt.expression.arguments[0];
  if (!arg) return null;
  const text = arg.type === 'Literal' && typeof arg.value === 'string' ? arg.value
    : arg.type === 'TemplateLiteral' ? arg.quasis[0].value.cooked : null;
  return text !== null && text.startsWith('\n') && text.trim() ? text.trim() : null;
};

// The root of a call chain and the property names along it: `test.describe.skip(...)` is root `test`,
// properties skip and describe; `it.each(rows)(...)` is root `it`, property each.
const chainOf = (callee) => {
  const props = [];
  let e = callee;
  for (;;) {
    if (e.type === 'MemberExpression') {
      if (!e.computed && e.property.type === 'Identifier') props.push(e.property.name);
      e = e.object;
    } else if (e.type === 'CallExpression') e = e.callee;
    else break;
  }
  return { root: e.type === 'Identifier' ? e.name : e.type === 'ThisExpression' ? 'this' : null, props };
};

const blockOf = (node) => {
  if (node.type !== 'ExpressionStatement' || node.expression.type !== 'CallExpression') return null;
  const call = node.expression;
  const { root, props } = chainOf(call.callee);
  const title = call.arguments[0];
  if (!BLOCKS.has(root) || !title || title.type !== 'Literal' || typeof title.value !== 'string') return null;
  const marks = props.filter((p) => SKIPS.has(p)).map((p) => `.${p}`);
  if (root.startsWith('x')) marks.push(root);
  // fit, fdescribe and ftest are the focus markers of a test block only where they take a test body: a call such as
  // `fit('linear', data)` is not a block at all.
  if (FOCUSED.has(root)) {
    if (!call.arguments.some((a) => a.type === 'ArrowFunctionExpression' || a.type === 'FunctionExpression')) return null;
    marks.push(root);
  }
  return { title: title.value, marks, node };
};

// A call of skip, todo or fixme that is not a test block and is a call of the test framework (`test.skip(cond, why)`,
// `t.skip()`, `this.skip()`): it stops (or may stop) the test it sits in. A skip of anything else (`cursor.skip(10)`,
// `stream.skip()`) is not.
const FRAMEWORK_ROOTS = new Set(['test', 'it', 'describe', 'suite', 'specify', 't', 'ctx', 'this']);
const skipCallOf = (node) => {
  if (node.type !== 'ExpressionStatement' || node.expression.type !== 'CallExpression') return null;
  const { root, props } = chainOf(node.expression.callee);
  if (!FRAMEWORK_ROOTS.has(root) || !SKIP_CALLS.has(props[0])) return null;
  if (props.length > 1 && root !== 'test') return null;
  return props[0];
};

const units = [];
const names = new Map();
const makeUnit = (name, node, marks, whole) => {
  const seen = (names.get(name) || 0) + 1;
  names.set(name, seen);
  const unit = { name: seen > 1 ? `${name} #${seen}` : name, line: node.loc.start.line, assertions: [], guarded: [], marks, start: whole ? node.start : Infinity, end: whole ? node.end : 0 };
  units.push(unit);
  return unit;
};

let current = makeUnit('(top of the file)', tree, []);
const titles = [];

const walk = (node, guarded) => {
  if (!node || typeof node.type !== 'string') return;
  const block = blockOf(node);
  if (block) {
    titles.push(block.title);
    const outer = current;
    current = makeUnit(titles.join(' > '), node, block.marks, true);
    for (const child of children(node)) walk(child, false);
    current = outer;
    titles.pop();
    return;
  }
  const skipCall = skipCallOf(node);
  if (skipCall) current.marks.push(`.${skipCall}()`);
  const expr = node.type === 'ExpressionStatement' && node.expression.type === 'AwaitExpression' ? node.expression.argument : node.expression;
  if (node.type === 'ExpressionStatement' && expr.type === 'CallExpression' && ASSERTS.has(rootName(expr))) {
    const text = norm(src.slice(node.start, node.end));
    current.assertions.push(text);
    if (guarded) current.guarded.push(text);
  }
  const inner = guarded || ['IfStatement', 'ConditionalExpression', 'TryStatement', 'CatchClause', 'SwitchStatement'].includes(node.type)
    || (node.type === 'LogicalExpression' && node.operator !== '??');
  for (const child of children(node)) walk(child, inner);
};

const children = (node) => {
  const list = [];
  for (const key of Object.keys(node)) {
    const value = node[key];
    if (Array.isArray(value)) list.push(...value.filter((v) => v && typeof v.type === 'string'));
    else if (value && typeof value.type === 'string') list.push(value);
  }
  return list;
};

for (const stmt of tree.body) {
  const heading = headingOf(stmt);
  if (heading) {
    current = makeUnit(heading, stmt, []);
    continue;
  }
  if (!blockOf(stmt)) {
    current.end = Math.max(current.end, stmt.end);
    current.start = Math.min(current.start, stmt.start);
  }
  walk(stmt, false);
}
// A section's source (for telling a renamed section from a changed one): from its heading to its last statement.
for (const unit of units) {
  unit.source = unit.end > unit.start ? norm(src.slice(unit.start, unit.end)) : '';
  delete unit.start;
  delete unit.end;
}
out({ units });
