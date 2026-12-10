// A signature on an abstract receiver may name only a contract. Look for one
// implementation body among the project's concrete subclasses with that heritage.
function implementationFinder(ts, program, checker) {
  let concrete;
  const abstract = node => node.modifiers?.some(m => m.kind === ts.SyntaxKind.AbstractKeyword);
  function subclasses() {
    const byBase = new Map();
    function visit(node) {
      if (ts.isClassLike(node) && !abstract(node)) {
        const type = node.name ? checker.getTypeAtLocation(node.name)
          : checker.getTypeAtLocation(node).getConstructSignatures()[0]?.getReturnType();
        const seen = new Set();
        const bases = [...(type?.getBaseTypes?.() ?? [])];
        while (bases.length) {
          const base = bases.pop();
          const symbol = base.getSymbol();
          if (!symbol || seen.has(symbol)) continue;
          seen.add(symbol);
          if (!byBase.has(symbol)) byBase.set(symbol, []);
          byBase.get(symbol).push(type);
          bases.push(...(base.getBaseTypes?.() ?? []));
        }
      }
      ts.forEachChild(node, visit);
    }
    for (const file of program.getSourceFiles()) {
      if (!file.isDeclarationFile) visit(file);
    }
    return byBase;
  }
  return expr => {
    const members = [];
    while (ts.isPropertyAccessExpression(expr)) {
      members.unshift(expr.name.text);
      expr = expr.expression;
      const type = checker.getNonNullableType(checker.getTypeAtLocation(expr));
      const symbol = type.getSymbol();
      if (!symbol?.declarations?.some(d => ts.isClassDeclaration(d) && abstract(d))) continue;
      concrete ??= subclasses();
      const bodies = new Set();
      for (let candidate of concrete.get(symbol) ?? []) {
        for (const member of members) {
          const property = candidate.getProperty(member);
          if (!property) return null;
          candidate = checker.getTypeOfSymbolAtLocation(property, property.valueDeclaration ?? expr);
        }
        const signatures = candidate.getCallSignatures();
        if (!signatures.length) return null;
        for (const signature of signatures) {
          if (!signature.declaration?.body) return null;
          bodies.add(signature.declaration);
        }
      }
      return bodies.size === 1 ? bodies.values().next().value : null;
    }
    return null;
  };
}
module.exports = { implementationFinder };
