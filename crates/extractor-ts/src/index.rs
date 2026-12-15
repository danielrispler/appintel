use crate::{
    ast::*,
    modules::{Lookup, Module},
};
use std::collections::{HashMap, HashSet};

/// The platform's own classes with a `delete` method, or a member with one.
pub(crate) fn is_collection(name: &str) -> bool {
    matches!(
        name,
        "Map"
            | "Set"
            | "WeakMap"
            | "WeakSet"
            | "URLSearchParams"
            | "Headers"
            | "FormData"
            | "URL"
            | "Request"
            | "Response"
    )
}

pub fn joined(prefix: &str, part: &str) -> String {
    if prefix.is_empty() {
        part.to_owned()
    } else if part.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix}.{part}")
    }
}
pub fn is_fn(n: &N) -> bool {
    matches!(
        kind(n),
        "ArrowFunctionExpression"
            | "FunctionExpression"
            | "FunctionDeclaration"
            | "TSDeclareFunction"
            | "TSEmptyBodyFunctionExpression"
    )
}
pub(crate) fn binding_ids<'a>(n: &'a N, out: &mut Vec<&'a N>) {
    match kind(n) {
        "Identifier" => out.push(n),
        "ObjectPattern" => {
            for prop in items(&n["properties"]) {
                binding_ids(
                    if kind(prop) == "RestElement" {
                        &prop["argument"]
                    } else {
                        &prop["value"]
                    },
                    out,
                )
            }
        }
        "ArrayPattern" => {
            for elem in items(&n["elements"]) {
                binding_ids(elem, out)
            }
        }
        "RestElement" => binding_ids(&n["argument"], out),
        "AssignmentPattern" => binding_ids(&n["left"], out),
        _ => {}
    }
}
pub struct Def<'a> {
    /// The node naming the declaration, where its definition fact is located.
    pub site: &'a N,
    pub value: &'a N,
    pub q: String,
    pub kind: &'static str,
    pub field: &'a str,
}
pub enum Export<'a> {
    Local(usize),
    Forward(&'a str, &'a str),
}
pub struct ExportSite<'a> {
    pub unit: &'a N,
    pub name: &'a str,
}
pub(crate) struct FunctionSite<'a> {
    pub file: &'a File,
    pub node: &'a N,
    pub symbol: &'a str,
}

pub struct Index<'a> {
    pub file: &'a File,
    pub defs: HashMap<usize, Def<'a>>,
    pub members: HashMap<(usize, String), usize>,
    /// A member declared under a name its owner already has, such as a static
    /// and an instance field, with the earlier declaration.
    pub twins: HashMap<usize, usize>,
    pub imported: HashMap<usize, (&'a str, &'a str)>,
    /// Parameters, variables and class fields declared as a collection.
    pub collections: HashSet<usize>,
    pub exports: HashMap<&'a str, Export<'a>>,
    pub commonjs_default: bool,
    pub stars: Vec<&'a str>,
    pub sites: Vec<ExportSite<'a>>,
    pub imports: Vec<(&'a N, &'a str, &'a str)>,
    pub modules: HashMap<&'a str, Module>,
    pub calls: Vec<&'a N>,
    pub tags: Vec<&'a N>,
    pub accesses: Vec<&'a N>,
    pub parents: HashMap<usize, &'a N>,
    functions: HashMap<usize, String>,
    anonymous_ordinals: HashMap<String, usize>,
}
impl<'a> Index<'a> {
    pub fn new(file: &'a File, lookup: &Lookup) -> Self {
        let mut ix = Self {
            file,
            defs: Default::default(),
            members: Default::default(),
            twins: Default::default(),
            imported: Default::default(),
            collections: Default::default(),
            exports: Default::default(),
            commonjs_default: false,
            stars: vec![],
            sites: vec![],
            imports: vec![],
            modules: Default::default(),
            calls: vec![],
            tags: vec![],
            accesses: vec![],
            parents: Default::default(),
            functions: Default::default(),
            anonymous_ordinals: Default::default(),
        };
        ix.visit(&file.tree, "", None);
        for stmt in items(&file.tree["body"]) {
            ix.export_stmt(stmt)
        }
        // Reuse declaration names used by call-edge targets. Export indexing
        // also supplies names for anonymous default and CommonJS exports.
        for def in ix.defs.values() {
            let node = unwrap(def.value);
            if def.field.is_empty() && !def.q.is_empty() && is_fn(node) {
                ix.functions
                    .insert(node as *const N as usize, def.q.clone());
            }
        }
        let specs = ix
            .imports
            .iter()
            .map(|(_, s, _)| *s)
            .chain(ix.stars.iter().copied())
            .chain(ix.exports.values().filter_map(|e| match e {
                Export::Forward(s, _) => Some(*s),
                _ => None,
            }))
            .collect::<Vec<_>>();
        for spec in specs {
            ix.modules
                .entry(spec)
                .or_insert_with(|| lookup.resolve(&file.path, spec));
        }
        ix
    }
    fn add(
        &mut self,
        id: &'a N,
        value: &'a N,
        prefix: &str,
        kind: &'static str,
        field: &'a str,
    ) -> String {
        let q = joined(prefix, name(id));
        self.defs.insert(
            start(id),
            Def {
                site: id,
                value,
                q: q.clone(),
                kind,
                field,
            },
        );
        q
    }
    fn is_platform_collection(&self, id: &N) -> bool {
        is_collection(name(id)) && !self.file.bindings.contains_key(&start(id))
    }
    /// Whether a type is a collection, or a union of them with null or
    /// undefined.
    fn collection_type(&self, ty: &N) -> bool {
        match kind(ty) {
            "TSTypeReference" => self.is_platform_collection(&ty["typeName"]),
            "TSUnionType" => items(&ty["types"]).iter().all(|ty| {
                matches!(kind(ty), "TSNullKeyword" | "TSUndefinedKeyword")
                    || self.collection_type(ty)
            }),
            _ => false,
        }
    }
    fn visit(&mut self, n: &'a N, prefix: &str, owner: Option<usize>) {
        let mut scope = prefix.to_owned();
        let mut next_owner = None;
        if self.collection_type(&n["typeAnnotation"]["typeAnnotation"]) {
            self.collections.insert(start(match kind(n) {
                "PropertyDefinition" => &n["key"],
                _ => n,
            }));
        }
        if kind(n) == "AssignmentPattern"
            && kind(&n["right"]) == "NewExpression"
            && self.is_platform_collection(&n["right"]["callee"])
        {
            self.collections.insert(start(&n["left"]));
        }
        match kind(n) {
            "ImportDeclaration" => {
                let s = name(&n["source"]);
                let specs = items(&n["specifiers"]);
                if specs.is_empty() {
                    self.imports.push((&n["source"], s, "*"))
                }
                for v in specs {
                    let id = &v["local"];
                    let export = match kind(v) {
                        "ImportSpecifier" => name(&v["imported"]),
                        "ImportDefaultSpecifier" => "default",
                        _ => "*",
                    };
                    self.imported.insert(start(id), (s, export));
                    self.imports.push((id, s, export));
                }
            }
            "ImportExpression" => {
                self.imports
                    .push((&n["source"], name_literal(&n["source"]), "*"))
            }
            "NewExpression" | "CallExpression" => {
                self.calls.push(n);
                if self.is_require(n) {
                    let arg = &n["arguments"][0];
                    if !arg.is_null() {
                        self.imports.push((arg, name_literal(arg), "*"))
                    }
                }
            }
            "TaggedTemplateExpression" => self.tags.push(n),
            "MemberExpression" => self.accesses.push(n),
            "VariableDeclarator" => {
                let id = &n["id"];
                let v = &n["init"];
                if kind(id) == "Identifier" {
                    scope = self.add(
                        id,
                        v,
                        prefix,
                        if is_fn(v) { "function" } else { "variable" },
                        "",
                    );
                    next_owner = Some(start(id));
                } else {
                    let mut ids = vec![];
                    binding_ids(id, &mut ids);
                    for var in ids {
                        self.add(var, &N::Null, prefix, "variable", "");
                    }

                    for p in items(&id["properties"]) {
                        let id = &p["value"];
                        if kind(id) == "Identifier" {
                            self.add(id, v, prefix, "variable", name(&p["key"]));
                        }
                    }
                }
            }
            "FunctionDeclaration"
            | "TSDeclareFunction"
            | "ClassDeclaration"
            | "TSInterfaceDeclaration"
            | "TSTypeAliasDeclaration"
            | "TSEnumDeclaration"
            | "TSModuleDeclaration" => {
                let id = &n["id"];
                let k = match kind(n) {
                    "ClassDeclaration" => "class",
                    "TSInterfaceDeclaration" => "interface",
                    "TSTypeAliasDeclaration" => "type",
                    "TSEnumDeclaration" => "enum",
                    "TSModuleDeclaration" => "namespace",
                    _ => "function",
                };
                if !id.is_null() {
                    scope = self.add(id, n, prefix, k, "");
                    next_owner = Some(start(id));
                }
            }
            "ClassBody" | "ObjectExpression" => next_owner = owner,
            "MethodDefinition" | "PropertyDefinition" | "Property"
                if owner.is_some() && !name(&n["key"]).is_empty() =>
            {
                let id = &n["key"];
                let v = &n["value"];
                let method = is_fn(v);
                // Attach literal object fields to their actual owning declaration.
                if method
                    || matches!(
                        kind(v),
                        "ObjectExpression" | "NewExpression" | "CallExpression"
                    )
                    || kind(n) == "PropertyDefinition"
                {
                    scope = self.add(
                        id,
                        v,
                        prefix,
                        if method { "method" } else { "property" },
                        "",
                    );
                    let key = (owner.unwrap(), member_name(id, name(id)));
                    if let Some(twin) = self.members.insert(key, start(id)) {
                        self.twins.insert(start(id), twin);
                    }
                    next_owner = Some(start(id));
                }
                if n["kind"] == "constructor" {
                    for param in items(&v["params"]) {
                        self.parameter_property(param, owner.unwrap());
                    }
                }
            }
            _ => {}
        }
        if is_fn(n) {
            // The declaration index names bound functions. Inline callbacks
            // need their own symbol even when no call edge can name them.
            let symbol = if kind(n) != "FunctionDeclaration" || name(&n["id"]).is_empty() {
                let ordinal = self.anonymous_ordinals.entry(scope.clone()).or_default();
                let symbol = joined(&scope, &format!("<anonymous:{}>", *ordinal));
                *ordinal += 1;
                symbol
            } else {
                joined(prefix, name(&n["id"]))
            };
            self.functions.insert(n as *const N as usize, symbol);
        }
        children(n, |child| {
            self.parents.insert(child as *const N as usize, n);
            let child_owner = match kind(n) {
                "ClassDeclaration" | "ClassExpression" if std::ptr::eq(child, &n["body"]) => {
                    next_owner
                }
                "VariableDeclarator" if std::ptr::eq(child, &n["init"]) => next_owner,
                "Property" | "PropertyDefinition" if std::ptr::eq(child, &n["value"]) => next_owner,
                "ObjectExpression" | "ClassBody" => next_owner,
                _ => None,
            };
            self.visit(child, &scope, child_owner)
        });
    }
    /// `constructor(private c: C)` declares the field `c`. It has no name of
    /// its own, so it adds no definition fact.
    fn parameter_property(&mut self, param: &'a N, class: usize) {
        if kind(param) != "TSParameterProperty" {
            return;
        }
        let param = &param["parameter"];
        let (id, value) = match kind(param) {
            "AssignmentPattern" => (&param["left"], &param["right"]),
            _ => (param, &N::Null),
        };
        self.members.insert((class, name(id).to_owned()), start(id));
        self.defs.insert(
            start(id),
            Def {
                site: id,
                value,
                q: String::new(),
                kind: "property",
                field: "",
            },
        );
    }
    pub(crate) fn function_at(&self, node: &'a N) -> Option<FunctionSite<'_>> {
        let symbol = self.functions.get(&(node as *const N as usize))?;
        Some(FunctionSite {
            file: self.file,
            node,
            symbol,
        })
    }

    pub(crate) fn enclosing_function(&self, mut node: &'a N) -> Option<FunctionSite<'_>> {
        loop {
            node = self.parent(node)?;
            if let Some(function) = self.function_at(node) {
                return Some(function);
            }
        }
    }

    pub fn call_at(&self, site: usize) -> Option<&'a N> {
        self.calls
            .iter()
            .copied()
            .find(|n| *n as *const N as usize == site)
    }
    pub fn parent(&self, n: &N) -> Option<&'a N> {
        self.parents.get(&(n as *const N as usize)).copied()
    }
    /// The call that takes the inline callback around `n` whose parameter `b` is.
    pub fn callback_taker(&self, mut n: &'a N, b: usize) -> Option<&'a N> {
        loop {
            let outer = self.parent(n)?;
            if is_fn(n) {
                let mut params = vec![];
                (items(&n["params"]).iter()).for_each(|param| binding_ids(param, &mut params));
                if params.iter().any(|id| start(id) == b) {
                    return (kind(outer) == "CallExpression").then_some(outer);
                }
            }
            n = outer;
        }
    }
    pub fn is_require(&self, n: &N) -> bool {
        let c = &n["callee"];
        kind(n) == "CallExpression"
            && kind(c) == "Identifier"
            && name(c) == "require"
            && !self.file.bindings.contains_key(&start(c))
    }
    fn export_stmt(&mut self, n: &'a N) {
        let d = &n["declaration"];
        let s = name(&n["source"]);
        match kind(n) {
            "ExpressionStatement"
                if kind(&n["expression"]) == "AssignmentExpression"
                    && n["expression"]["operator"] == "=" =>
            {
                let assignment = &n["expression"];
                let lhs = &assignment["left"];
                let rhs = &assignment["right"];
                let obj = &lhs["object"];
                let global = |node: &N, key: &str| {
                    kind(node) == "Identifier"
                        && name(node) == key
                        && !self.file.bindings.contains_key(&start(node))
                };
                let key = if global(obj, "module") && prop(lhs) == "exports" {
                    self.commonjs_default = true;
                    "default"
                } else if global(obj, "exports")
                    || (global(&obj["object"], "module") && prop(obj) == "exports")
                {
                    prop(lhs)
                } else {
                    return;
                };
                if key.is_empty() {
                    return;
                }
                if kind(rhs) == "Identifier"
                    && let Some(b) = self.file.bindings.get(&start(rhs))
                {
                    self.exports.insert(key, Export::Local(*b));
                } else {
                    let unit = &lhs["property"];
                    let b = start(unit);
                    self.defs.insert(
                        b,
                        Def {
                            site: unit,
                            value: rhs,
                            q: key.into(),
                            kind: if is_fn(rhs) { "function" } else { "variable" },
                            field: "",
                        },
                    );
                    self.exports.insert(key, Export::Local(b));
                    if kind(rhs) == "ObjectExpression" {
                        for p in items(&rhs["properties"]) {
                            let id = &p["key"];
                            let v = &p["value"];
                            if name(id).is_empty() {
                                continue;
                            }
                            if let Some(b) = self.file.bindings.get(&start(v))
                                && kind(v) == "Identifier"
                            {
                                self.exports.insert(name(id), Export::Local(*b));
                                self.members.insert((start(unit), name(id).into()), *b);
                            } else {
                                self.add(
                                    id,
                                    v,
                                    "",
                                    if is_fn(v) { "method" } else { "property" },
                                    "",
                                );
                                self.exports.insert(name(id), Export::Local(start(id)));
                                self.members
                                    .insert((start(unit), name(id).into()), start(id));
                            }
                        }
                    }
                }
            }
            "ExportAllDeclaration" => {
                if n["exported"].is_null() {
                    self.stars.push(s)
                } else {
                    self.exports
                        .insert(name(&n["exported"]), Export::Forward(s, "*"));
                }
            }
            "ExportDefaultDeclaration" => {
                let id = if kind(d) == "Identifier" {
                    d
                } else if !d["id"].is_null() {
                    &d["id"]
                } else {
                    d
                };
                let b = self
                    .file
                    .bindings
                    .get(&start(id))
                    .copied()
                    .unwrap_or(start(id));
                self.defs.entry(b).or_insert_with(|| Def {
                    site: id,
                    value: d,
                    q: "default".into(),
                    kind: if is_fn(d) {
                        "function"
                    } else if kind(d) == "ClassDeclaration" {
                        "class"
                    } else {
                        "variable"
                    },
                    field: "",
                });
                self.exports.insert("default", Export::Local(b));
                self.sites.push(ExportSite {
                    unit: id,
                    name: "default",
                });
            }
            "ExportNamedDeclaration" => {
                let mut ids = Vec::new();
                if kind(d) == "VariableDeclaration" {
                    for v in items(&d["declarations"]) {
                        binding_ids(&v["id"], &mut ids)
                    }
                } else if !d["id"].is_null() {
                    ids.push(&d["id"])
                }
                for id in ids {
                    if !name(id).is_empty() {
                        self.exports.insert(name(id), Export::Local(start(id)));
                        self.sites.push(ExportSite {
                            unit: id,
                            name: name(id),
                        });
                    }
                }
                for v in items(&n["specifiers"]) {
                    let id = &v["local"];
                    let exp = &v["exported"];
                    let key = name(exp);
                    if !s.is_empty() {
                        self.exports.insert(key, Export::Forward(s, name(id)));
                    } else if let Some(b) = self.file.bindings.get(&start(id)) {
                        self.exports.insert(key, Export::Local(*b));
                    }
                    self.sites.push(ExportSite {
                        unit: exp,
                        name: key,
                    });
                }
            }
            _ => {}
        }
    }
}
pub fn name_literal(n: &N) -> &str {
    if kind(n) == "Literal" {
        n["value"].as_str().unwrap_or("")
    } else {
        ""
    }
}
