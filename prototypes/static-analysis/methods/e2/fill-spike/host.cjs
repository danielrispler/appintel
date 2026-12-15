const fs = require('node:fs');
const path = require('node:path');
const { projects } = require('../c6/project.cjs');
const { query } = require('./query.cjs');
const [root, lib] = process.argv.slice(2);
const ts = require(path.join(lib, 'typescript.js'));
if (ts.version !== '6.0.3') throw Error('expected TypeScript 6.0.3');
const { parsed, queries } = JSON.parse(fs.readFileSync(0, 'utf8'));
const scope = new Set(parsed);
const project = projects(ts, lib, root, new Set(queries.map(q => q.unit.path)));

function exactNode(file, unit) {
  function offset(line, col) {
    const starts = file.getLineStarts();
    if (!(line > 0 && line <= starts.length && col > 0)) return -1;
    const start = starts[line - 1];
    const text = file.text.slice(start, starts[line] ?? file.end).replace(/[\r\n]+$/, '');
    const points = Array.from(text);
    return col <= points.length + 1 ? start + points.slice(0, col - 1).join('').length : -1;
  }
  const start = offset(unit.sl, unit.sc);
  const end = offset(unit.el, unit.ec);
  if (start < 0 || end <= start) return null;
  let node = ts.getTokenAtPosition(file, start);
  while (node && node.getStart(file) === start && node.end <= end) {
    if (node.end === end) return node;
    node = node.parent;
  }
  return null;
}

const values = [];
let tenMs = null;
let buildMs = 0;
const loaded = new Set();
for (const q of queries) {
  const start = performance.now();
  const { program, checker, implementation } = project(q.unit.path);
  if (!loaded.has(program)) {
    buildMs += performance.now() - start;
    loaded.add(program);
  }
  const file = program.getSourceFile(path.join(root, q.unit.path));
  const node = file && exactNode(file, q.unit);
  values.push(query(ts, checker, implementation, node, q, root, scope) ?? null);
  if (values.length === 1) fs.writeSync(1, 'first\n');
  if (values.length === 10) tenMs = performance.now();
}
fs.writeFileSync(1, JSON.stringify({ values, programs: loaded.size, program_build_ms: buildMs, cold_ten_ms: tenMs }));
