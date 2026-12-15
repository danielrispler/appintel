const path = require('node:path');

// One exact unit and one unresolved key field in; a string or an abstention out.
function query(ts, checker, implementation, node, request, root, parsed) {
  if (!node) return null;
  const { field, key } = request;
  const symbol = n => n && checker.getSymbolAtLocation(ts.isPropertyAccessExpression(n) ? n.name : n);
  function declaration(s) {
    if (s?.flags & ts.SymbolFlags.Alias) s = checker.getAliasedSymbol(s);
    return s?.valueDeclaration ?? s?.declarations?.[0];
  }
  function init(n) {
    const d = declaration(symbol(n));
    return d?.initializer;
  }
  function binding(n) {
    const s = symbol(n);
    for (const d of s?.declarations ?? []) {
      const imp = ts.findAncestor(d, ts.isImportDeclaration);
      if (!imp) continue;
      // A baseUrl or paths import can look just like a bare npm package.
      const mod = checker.getSymbolAtLocation(imp.moduleSpecifier);
      if (mod?.declarations?.some(d => ts.isSourceFile(d) && path.relative(root, d.fileName).split(path.sep)[0] !== '..')) continue;
      const spec = imp.moduleSpecifier.text;
      if (ts.isImportSpecifier(d)) return [spec, (d.propertyName ?? d.name).text];
      if (ts.isImportClause(d)) return [spec, 'default'];
      if (ts.isNamespaceImport(d)) return [spec, '*'];
    }
    if (n && ts.isPropertyAccessExpression(n)) {
      const base = binding(n.expression);
      if (base?.[1] === '*') return [base[0], n.name.text];
    }
    return null;
  }
  function relative(d) {
    const p = path.relative(root, d.getSourceFile().fileName);
    return parsed.has(p) ? p : null;
  }
  function edge() {
    const call = node.parent;
    if (!(ts.isCallExpression(call) || ts.isNewExpression(call)) || call.expression !== node) return null;
    let d = checker.getResolvedSignature(call)?.declaration;
    if (ts.isNewExpression(call)) {
      const cls = declaration(symbol(node));
      if (cls && ts.isClassDeclaration(cls)) d = cls;
    }
    if (d && !d.body && !ts.isClassDeclaration(d)) d = implementation(node);
    if (!d || !relative(d) || (!d.body && !ts.isClassDeclaration(d))) return null;
    // A union call signature can have a representative declaration without a unique destination.
    const type = checker.getTypeAtLocation(node);
    if (type.isUnion() && type.types.filter(t => !(t.flags & (ts.TypeFlags.Null | ts.TypeFlags.Undefined))).length > 1) return null;
    if (ts.isConstructorDeclaration(d)) d = d.parent;
    if (ts.isArrowFunction(d) || ts.isFunctionExpression(d)) {
      if (!(ts.isVariableDeclaration(d.parent) || ts.isPropertyAssignment(d.parent) || ts.isPropertyDeclaration(d.parent))) return null;
      d = d.parent;
    }
    const names = [];
    for (let part = d; part && !ts.isSourceFile(part); part = part.parent) {
      if (part.name && (part === d || ts.isFunctionDeclaration(part) || ts.isClassDeclaration(part)
          || ts.isMethodDeclaration(part) || ts.isVariableDeclaration(part)
          || ts.isPropertyAssignment(part) || ts.isPropertyDeclaration(part))) {
        if (!ts.isIdentifier(part.name) && !ts.isPrivateIdentifier(part.name) && !ts.isStringLiteralLike(part.name)) return null;
        names.unshift(part.name.text);
      } else if (part === d && part.modifiers?.some(m => m.kind === ts.SyntaxKind.DefaultKeyword)) {
        names.unshift('default');
      } else if (part === d) return null;
    }
    return 'repo:' + relative(d) + '#' + names.join('.');
  }
  const unwrap = n => {
    while (n && (ts.isParenthesizedExpression(n) || ts.isAsExpression(n) || ts.isNonNullExpression(n)
      || ts.isSatisfiesExpression(n) || ts.isAwaitExpression(n))) n = n.expression;
    return n;
  };
  const factories = ['pgTable', 'mysqlTable', 'sqliteTable', 'singlestoreTable'];
  const schemas = ['pgSchema', 'mysqlSchema', 'singlestoreSchema'];
  // The table a `pgTable("x", …)` or `pgSchema("s").table("x", …)` call creates.
  function table(factory) {
    factory = unwrap(factory);
    if (!factory || !ts.isCallExpression(factory)) return null;
    const callee = factory.expression;
    const api = binding(callee);
    let ok = api?.[0].startsWith('drizzle-orm/') && factories.includes(api[1]);
    if (!ok && ts.isPropertyAccessExpression(callee) && callee.name.text === 'table') {
      const schema = unwrap(init(callee.expression));
      const made = schema && ts.isCallExpression(schema) && binding(schema.expression);
      ok = made?.[0].startsWith('drizzle-orm/') && schemas.includes(made[1]);
    }
    const arg = factory.arguments[0];
    if (!ok || !arg) return null;
    const name = checker.getTypeAtLocation(arg);
    return name.isStringLiteral() ? name.value : null;
  }
  // The table an expression names, through local `const a = b` aliases.
  function tableOf(n, depth = 0) {
    n = unwrap(n);
    if (!n || depth > 8) return null;
    if (ts.isCallExpression(n)) return table(n);
    if (!ts.isIdentifier(n) && !ts.isPropertyAccessExpression(n)) return null;
    const d = declaration(symbol(n));
    return d && ts.isVariableDeclaration(d) && (d.parent.flags & ts.NodeFlags.Const) ? tableOf(d.initializer, depth + 1) : null;
  }
  // The type of the schema object a Drizzle client expression was made with.
  function schemaType(n, depth = 0) {
    n = unwrap(n);
    if (!n || depth > 8) return null;
    if (ts.isCallExpression(n)) {
      const api = binding(n.expression);
      if (api?.[1] === 'drizzle' && api[0].startsWith('drizzle-orm/')) {
        for (const arg of n.arguments) {
          const p = checker.getTypeAtLocation(arg).getProperty('schema');
          if (p) return checker.getTypeOfSymbolAtLocation(p, arg);
        }
        return null;
      }
      const d = checker.getResolvedSignature(n)?.declaration;
      if (!d?.body || !relative(d)) return null;
      if (d.type) return schemaTypeNode(d.type, depth + 1);
      if (!ts.isBlock(d.body)) return schemaType(d.body, depth + 1);
      const returns = [];
      (function visit(x) {
        if (ts.isReturnStatement(x)) returns.push(x.expression);
        else if (!ts.isFunctionLike(x)) ts.forEachChild(x, visit);
      })(d.body);
      return returns.length === 1 ? schemaType(returns[0], depth + 1) : null;
    }
    const d = declaration(symbol(n));
    if (!d) return null;
    if (d.type) return schemaTypeNode(d.type, depth + 1);
    if (ts.isParameter(d) && ts.isFunctionLike(d.parent) && ts.isCallExpression(d.parent.parent)) {
      // `db.transaction(async (tx) => …)`: tx has db's schema.
      const call = d.parent.parent;
      return ts.isPropertyAccessExpression(call.expression) && call.expression.name.text === 'transaction'
        && call.arguments[0] === d.parent && d.parent.parameters[0] === d
        ? schemaType(call.expression.expression, depth + 1) : null;
    }
    return d.initializer ? schemaType(d.initializer, depth + 1) : null;
  }
  // `PgDatabase<…, typeof schema>` and aliases of it.
  function schemaTypeNode(t, depth) {
    if (depth > 8 || !ts.isTypeReferenceNode(t)) return null;
    const api = binding(t.typeName);
    if (api) {
      if (!api[0].startsWith('drizzle-orm/') || !/Database$/.test(api[1])) return null;
      const q = t.typeArguments?.find(ts.isTypeQueryNode);
      return q ? checker.getTypeAtLocation(q) : null;
    }
    let s = checker.getSymbolAtLocation(t.typeName);
    if (s?.flags & ts.SymbolFlags.Alias) s = checker.getAliasedSymbol(s);
    const d = s?.declarations?.[0];
    return d && ts.isTypeAliasDeclaration(d) ? schemaTypeNode(d.type, depth + 1) : null;
  }
  function drizzleModel() {
    if (!ts.isPropertyAccessExpression(node)) return null;
    const model = node.expression;
    if (ts.isPropertyAccessExpression(model) && ts.isPropertyAccessExpression(model.expression)
        && model.expression.name.text === 'query') {
      let s = schemaType(model.expression.expression)?.getProperty(model.name.text);
      if (!s) return null;
      const short = s.declarations?.[0];
      if (short && ts.isShorthandPropertyAssignment(short)) s = checker.getShorthandAssignmentValueSymbol(short);
      const d = declaration(s);
      const value = d && (ts.isVariableDeclaration(d) || ts.isPropertyAssignment(d)) ? d.initializer : null;
      return value ? tableOf(value) : null;
    }
    // insert/update/delete take the table directly; select takes it at .from().
    let call = node.parent;
    if (!ts.isCallExpression(call)) return null;
    if (['select', 'selectDistinct', 'selectDistinctOn'].includes(node.name.text)) {
      while (ts.isPropertyAccessExpression(call.parent) && ts.isCallExpression(call.parent.parent)) {
        const method = call.parent.name.text;
        call = call.parent.parent;
        if (method === 'from') return tableOf(call.arguments[0]);
      }
      return null;
    }
    return ['insert', 'update', 'delete'].includes(node.name.text) ? tableOf(call.arguments[0]) : null;
  }
  // Whether an expression is a Prisma client (or its transaction client).
  function isPrisma(n, depth = 0) {
    n = unwrap(n);
    if (!n || depth > 8) return false;
    if (ts.isNewExpression(n)) {
      const api = binding(n.expression);
      return api?.[0] === '@prisma/client' && api[1] === 'PrismaClient';
    }
    if (ts.isBinaryExpression(n) && [ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.BarBarToken].includes(n.operatorToken.kind)) {
      return isPrisma(n.left, depth + 1) && isPrisma(n.right, depth + 1);
    }
    const d = declaration(symbol(n));
    if (!d) return false;
    if (d.type) {
      const parts = (ts.isUnionTypeNode(d.type) ? d.type.types : [d.type]).filter(t => t.kind !== ts.SyntaxKind.UndefinedKeyword
        && !(ts.isLiteralTypeNode(t) && t.literal.kind === ts.SyntaxKind.NullKeyword));
      return parts.length > 0 && parts.every(t => {
        if (!ts.isTypeReferenceNode(t)) return false;
        const name = t.typeName;
        if (ts.isQualifiedName(name)) {
          const ns = binding(name.left);
          return ns?.[0] === '@prisma/client' && ns[1] === 'Prisma' && name.right.text === 'TransactionClient';
        }
        const api = binding(name);
        return api?.[0] === '@prisma/client' && api[1] === 'PrismaClient';
      });
    }
    if (ts.isParameter(d) && ts.isFunctionLike(d.parent) && ts.isCallExpression(d.parent.parent)) {
      const call = d.parent.parent;
      return ts.isPropertyAccessExpression(call.expression) && call.expression.name.text === '$transaction'
        && call.arguments[0] === d.parent && isPrisma(call.expression.expression, depth + 1);
    }
    if (ts.isExportAssignment(d)) return isPrisma(d.expression, depth + 1);
    return (ts.isVariableDeclaration(d) || ts.isPropertyDeclaration(d)) && d.initializer ? isPrisma(d.initializer, depth + 1) : false;
  }
  // Resolve an explicit imported client annotation or constructor, including nullable annotations.
  function clientPackage(expr) {
    const d = declaration(symbol(expr));
    if (!d) return null;
    const type = d.type;
    const alternatives = type && ts.isUnionTypeNode(type) ? type.types : type ? [type] : [];
    const packages = new Set();
    for (const t of alternatives) {
      if (t.kind === ts.SyntaxKind.UndefinedKeyword || (ts.isLiteralTypeNode(t) && t.literal.kind === ts.SyntaxKind.NullKeyword)) continue;
      const api = ts.isTypeReferenceNode(t) && binding(t.typeName);
      if (!api) return null;
      packages.add(api[0]);
    }
    if (!alternatives.length && d.initializer && ts.isNewExpression(d.initializer)) {
      const api = binding(d.initializer.expression);
      if (api) packages.add(api[0]);
    }
    if (packages.size !== 1) return null;
    const [pkg] = packages;
    return /^(?:@[\w.-]+\/)?[\w][\w.-]*$/.test(pkg) ? pkg : null;
  }
  if (request.class === 'call_edge' && field === 'target') return edge();
  if (request.class === 'orm_site' && field === 'model' && key.orm === 'drizzle') return drizzleModel();
  if (request.class === 'orm_site' && field === 'orm' && ts.isPropertyAccessExpression(node)
      && ts.isPropertyAccessExpression(node.expression) && isPrisma(node.expression.expression)) return 'prisma';
  if (request.class === 'outbound_call' && field === 'package') {
    let receiver = node;
    for (const member of key.operation.split('.').reverse()) {
      if (!ts.isPropertyAccessExpression(receiver) || receiver.name.text !== member) return null;
      receiver = receiver.expression;
    }
    return clientPackage(receiver);
  }
  if (request.class === 'env_key' && field === 'name' && ts.isElementAccessExpression(node)) {
    const name = checker.getTypeAtLocation(node.argumentExpression);
    if (name.isStringLiteral()) return name.value;
  }
  if (request.class === 'import_resolution' && field === 'target') {
    let d = declaration(symbol(node));
    if (d && !d.body && !ts.isClassDeclaration(d)) d = implementation(node);
    if (!d || !relative(d)) return null;
    if (ts.isSourceFile(d)) return 'repo:' + relative(d);
    const mod = checker.getSymbolAtLocation(d.getSourceFile());
    if (!mod) return null;
    const exports = checker.getExportsOfModule(mod).filter(s => declaration(s) === d);
    if (exports.length === 1) return 'repo:' + relative(d) + '#' + exports[0].getName();
  }
  return null;
}

module.exports = { query };
