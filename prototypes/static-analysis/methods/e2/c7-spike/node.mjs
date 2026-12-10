import { readFileSync } from "node:fs";
import { join } from "node:path";
import { performance } from "node:perf_hooks";

const [engine, root] = process.argv.slice(2);
const queries = JSON.parse(process.argv[4]);
const config = join(root, "tsconfig.json");
const emit = (row) => console.log(JSON.stringify(row));

function open7(ts, ast) {
  const api = new ts.API({ cwd: root, useCaseSensitiveFileNames: true, runExternalCode: false });
  const snapshot = api.createSnapshot({ openProjects: [config] });
  const [project] = snapshot.getProjects();
  const { program, checker } = project;
  return {
    symbol: (file, pos) => checker.getSymbolAtPosition(file, pos),
    declaration: (symbol) => symbol.valueDeclaration?.resolve(),
    module(file, pos) {
      const token = ast.getTokenAtPosition(program.getSourceFile(file), pos);
      if (token.kind !== ast.SyntaxKind.StringLiteral) throw Error("expected import literal");
      return program.getResolvedModuleFromModuleSpecifier(token)?.resolvedFileName;
    },
    checker, alias: ts.SymbolFlags.Alias,
    files: () => program.getSourceFileNames(),
    close() { snapshot.dispose(); api.close(); },
  };
}

function open6(ts) {
  const parsed = ts.getParsedCommandLineOfConfigFile(config, {}, {
    ...ts.sys,
    onUnRecoverableConfigFileDiagnostic(d) { throw Error(String(d.messageText)); },
  });
  if (!parsed || parsed.errors.length) throw Error(JSON.stringify(parsed?.errors));
  const program = ts.createProgram(parsed.fileNames, parsed.options);
  const checker = program.getTypeChecker();
  const token = (file, pos) => ts.getTokenAtPosition(program.getSourceFile(file), pos);
  return {
    symbol: (file, pos) => checker.getSymbolAtLocation(token(file, pos)),
    declaration: (symbol) => symbol.valueDeclaration,
    module(file, pos) {
      const literal = token(file, pos);
      if (!ts.isStringLiteral(literal)) throw Error("expected import literal");
      return program.getResolvedModuleFromModuleSpecifier(literal)?.resolvedModule?.resolvedFileName;
    },
    checker, alias: ts.SymbolFlags.Alias,
    files: () => program.getSourceFiles().map((f) => f.fileName),
    close() {},
  };
}

const started = performance.now();
const client = engine === "node7"
  ? open7(await import("typescript/sync"), await import("typescript/ast"))
  : open6((await import("ts6")).default);
function declaration(file, pos) {
  let sym = client.symbol(file, pos);
  if (sym?.flags & client.alias) sym = client.checker.getAliasedSymbol(sym);
  const node = sym && client.declaration(sym);
  if (!node) return null;
  return { file: node.getSourceFile().fileName, start: node.pos, end: node.end, name: sym.name };
}
try {
  emit({ load_ms: performance.now() - started });
  for (const q of queries) {
    const start = performance.now();
    const answer = q.style
      ? { module: client.module(q.file, q.position) ?? "" }
      : { declaration: declaration(q.file, q.position) };
    emit({ answer, ms: performance.now() - start });
  }
  const bindings = queries.map((q) => ["default", "named"].includes(q.style)
    ? declaration(q.file, q.binding) : null);
  emit({ files: client.files(), bindings });
  // Hold the session through the final process-group RSS sample.
  await new Promise((done) => process.stdout.write("", done));
  readFileSync(0);
} finally {
  client.close();
}
