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
  function table(factory) {
    if (!factory || !ts.isCallExpression(factory)) return null;
    const api = binding(factory.expression);
    const arg = factory.arguments[0];
    if (api?.[0].startsWith('drizzle-orm/') &&
        ['pgTable', 'mysqlTable', 'sqliteTable', 'singlestoreTable'].includes(api[1]) && arg) {
      const name = checker.getTypeAtLocation(arg);
      if (name.isStringLiteral()) return name.value;
    }
    return null;
  }
  function drizzleModel() {
    if (!ts.isPropertyAccessExpression(node)) return null;
    const model = node.expression;
    if (ts.isPropertyAccessExpression(model) && ts.isPropertyAccessExpression(model.expression)
        && model.expression.name.text === 'query') {
      const db = init(model.expression.expression);
      if (!db || !ts.isCallExpression(db)) return null;
      const api = binding(db.expression);
      if (api?.[1] !== 'drizzle' || !api[0].startsWith('drizzle-orm/')) return null;
      for (const arg of db.arguments) {
        const schema = checker.getTypeAtLocation(arg).getProperty('schema');
        if (!schema) continue;
        const schemaType = checker.getTypeOfSymbolAtLocation(schema, arg);
        const d = declaration(schemaType.getProperty(model.name.text));
        const target = d && ts.isShorthandPropertyAssignment(d)
          ? declaration(checker.getShorthandAssignmentValueSymbol(d)) : d;
        const value = target?.initializer;
        const name = table(value) ?? (value && table(init(value)));
        if (name) return name;
      }
    }
    // insert/update/delete take the table directly; select takes it at .from().
    let call = node.parent;
    if (!ts.isCallExpression(call)) return null;
    if (['select', 'selectDistinct', 'selectDistinctOn'].includes(node.name.text)) {
      while (ts.isPropertyAccessExpression(call.parent) && ts.isCallExpression(call.parent.parent)) {
        const method = call.parent.name.text;
        call = call.parent.parent;
        if (method === 'from') return call.arguments[0] && table(init(call.arguments[0]));
      }
      return null;
    }
    return ['insert', 'update', 'delete'].includes(node.name.text) && call.arguments[0]
      ? table(init(call.arguments[0])) : null;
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
      && ts.isPropertyAccessExpression(node.expression) && clientPackage(node.expression.expression) === '@prisma/client') return 'prisma';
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
    const d = declaration(symbol(node));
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
