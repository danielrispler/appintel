// The fill queries of query.cjs, answered by the TypeScript 7.1 checker through its sync client.
// Only the classes M3 reads (orm_site, outbound_call): an adapter gives query.cjs the TypeScript 6 names it uses.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
const { query } = createRequire(import.meta.url)('./query.cjs');
const [root, pkg] = process.argv.slice(2);
const load = p => import(pathToFileURL(path.join(pkg, 'dist', p)).href);
const sync = await load('api/sync/api.js');
const ast = await load('ast/index.js');
const is = await load('ast/is.js');
const ts = { ...ast, ...is, SymbolFlags: sync.SymbolFlags, TypeFlags: sync.TypeFlags };
ts.findAncestor = (n, f) => { while (n && !f(n)) n = n.parent; return n; };
ts.isParameter = is.isParameterDeclaration ?? (n => n.kind === ts.SyntaxKind.Parameter);
ts.isStringLiteralLike = n => ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n);
ts.forEachChild ??= (n, f) => n.forEachChild(f);
for (const name of ['isFunctionLike', 'isStringLiteralLike', 'isTypeQueryNode', 'isExportAssignment', 'isImportClause',
  'isNonNullExpression', 'isSatisfiesExpression', 'isQualifiedName', 'isShorthandPropertyAssignment', 'isTypeAliasDeclaration'])
  if (typeof ts[name] !== 'function') console.error('missing in 7.1 ast:', name);
ts.isFunctionLike ??= n => ts.isFunctionDeclaration(n) || ts.isArrowFunction(n) || ts.isFunctionExpression(n)
  || ts.isMethodDeclaration(n) || ts.isConstructorDeclaration(n);

const { parsed, queries: all } = JSON.parse(fs.readFileSync(0, 'utf8'));
const wanted = q => q.class === 'orm_site' || q.class === 'outbound_call';
const started = performance.now();
const api = new sync.API({ cwd: root, useCaseSensitiveFileNames: true, runExternalCode: false, collectTiming: true });
const configOf = file => {
  for (let d = path.dirname(path.join(root, file)); ; d = path.dirname(d)) {
    if (fs.existsSync(path.join(d, 'tsconfig.json'))) return path.join(d, 'tsconfig.json');
    if (d === root || d === path.dirname(d)) return '';
  }
};
const configs = [...new Set(all.filter(wanted).map(q => configOf(q.unit.path)))].filter(Boolean);
// TypeScript 7 removed `baseUrl`; a config that still has it must get its meaning back through absolute `paths`.
const createPrograms = configs.map(config => {
  const { options, fileNames } = api.parseConfigFile(config);
  const { baseUrl, paths, ...compilerOptions } = options;
  const base = baseUrl ?? path.dirname(config);
  compilerOptions.paths = Object.fromEntries(Object.entries(paths ?? {}).map(([k, v]) => [k, v.map(t => path.resolve(base, t))]));
  if (baseUrl && !compilerOptions.paths['*']) compilerOptions.paths['*'] = [path.join(baseUrl, '*')];
  return { rootFiles: fileNames, compilerOptions };
});
const snapshot = api.createSnapshot({ createPrograms });
const projectOf = new Map(configs.map((c, i) => [c, snapshot.operation.createdPrograms[i].getProject()]));
const adapted = new Map();
function adapt(project) {
  const c = project.checker;
  const sym = s => s && new Proxy(s, { get(t, k) {
    if (k === 'declarations') return t.declarations.map(h => h.resolve()).filter(Boolean);
    if (k === 'valueDeclaration') return t.valueDeclaration?.resolve();
    if (k === 'raw') return t;
    const v = t[k]; return typeof v === 'function' ? v.bind(t) : v;
  } });
  const type = t => t && new Proxy(t, { get(x, k) {
    if (k === 'raw') return x;
    if (k === 'getProperty') return n => sym(c.getPropertyOfType(x, n));
    if (k === 'isStringLiteral') return () => !!(x.flags & ts.TypeFlags.StringLiteral);
    const v = x[k]; return typeof v === 'function' ? v.bind(x) : v;
  } });
  const raw = s => s?.raw ?? s;
  return {
    getSymbolAtLocation: n => sym(c.getSymbolAtLocation(n)),
    getAliasedSymbol: s => sym(c.getAliasedSymbol(raw(s))),
    getTypeAtLocation: n => type(c.getTypeAtLocation(n)),
    getTypeOfSymbolAtLocation: (s, n) => type(c.getTypeOfSymbolAtLocation(raw(s), n)),
    getShorthandAssignmentValueSymbol: n => sym(c.getShorthandAssignmentValueSymbol(n)),
    getResolvedSignature: n => {
      const d = c.getResolvedSignature(n)?.declaration;
      return d && { declaration: d.resolve ? d.resolve() : d };
    },
  };
}
function exactNode(file, unit, text) {
  const offset = (line, col) => {
    const lines = text.split('\n');
    let at = 0;
    for (let i = 0; i < line - 1; i++) at += lines[i].length + 1;
    return at + Array.from(lines[line - 1]).slice(0, col - 1).join('').length;
  };
  const start = offset(unit.sl, unit.sc), end = offset(unit.el, unit.ec);
  let node = ts.getTokenAtPosition(file, start);
  while (node && node.getStart(file) === start && node.end <= end) {
    if (node.end === end) return node;
    node = node.parent;
  }
  return null;
}
const scope = new Set(parsed);
const errors = {};
let outside = 0, first = null, asked = 0;
const loadMs = performance.now() - started;
const values = all.map(q => {
  if (!wanted(q)) return null;
  asked++;
  const name = path.join(root, q.unit.path);
  const project = projectOf.get(configOf(q.unit.path));
  const file = project?.program.getSourceFile(name);
  if (!file) { outside++; return null; }
  if (!adapted.has(project)) adapted.set(project, adapt(project));
  let v = null;
  try { v = query(ts, adapted.get(project), () => null, exactNode(file, q.unit, file.text), q, root, scope) ?? null; }
  catch (e) { const m = String(e.stack).split('\n').slice(0, 2).join(' ').slice(0, 300); errors[m] = (errors[m] ?? 0) + 1; }
  first ??= performance.now() - started;
  return v;
});
const total = performance.now() - started;
const timing = api.getTimingInfo();
snapshot.dispose(); api.close();
fs.writeFileSync(1, JSON.stringify({ values, asked, outside, errors, load_ms: loadMs, first_ms: first, total_ms: total, configs: configs.length, timing }));
