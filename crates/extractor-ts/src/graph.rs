use crate::{ast::*, index::*, modules::Module};
use appintel_model::ProviderPackages;
use std::collections::{HashMap, HashSet};
pub const U: &str = "unresolved";
pub fn is_drizzle(pkg: &str) -> bool {
    pkg == "drizzle-orm" || pkg.starts_with("drizzle-orm/")
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Def(usize, usize),
    Space(usize),
    Ext(String, String),
    Global(String),
    /// A platform collection or web object, or a member of one.
    Collection,
    // A value constructed by a library. Members of this value are not import-bound edges.
    Product {
        pkg: String,
        factory: String,
        member: String,
        file: usize,
        site: usize,
    },
    Unknown,
}
impl Origin {
    /// The member path on a Prisma client: empty for the client itself.
    pub fn prisma_member(&self) -> Option<&str> {
        match self {
            Origin::Product {
                pkg,
                factory,
                member,
                ..
            } if (pkg == "@prisma/client" || pkg.starts_with("@prisma/client/"))
                && matches!(factory.as_str(), "PrismaClient" | "default.PrismaClient") =>
            {
                Some(member)
            }
            _ => None,
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
enum Target {
    Decl(usize, usize, String),
    Space(String),
    Ext(String, String),
    Unknown,
}
pub struct Graph<'a> {
    pub files: Vec<Index<'a>>,
    /// Assignments to each declared class field, keyed by file and declaration.
    field_writes: HashMap<(usize, usize), Vec<&'a N>>,
    local_caches: HashMap<(usize, usize), &'a N>,
    pub redirected_requests: HashSet<(usize, usize)>,
    pub changed_endpoints: HashSet<(usize, usize)>,
    by_path: HashMap<String, usize>,
    providers: &'a ProviderPackages,
    /// Whether any file assigns a client's `defaults.baseURL` (or its
    /// `defaults`), so an axios call may get a base URL it does not show.
    pub axios_default_base: bool,
}
impl<'a> Graph<'a> {
    pub fn new(files: Vec<Index<'a>>, providers: &'a ProviderPackages) -> Self {
        let by_path = files
            .iter()
            .enumerate()
            .map(|(i, x)| (x.file.path.clone(), i))
            .collect();
        let axios_default_base = files.iter().any(assigns_default_base);
        let mut graph = Self {
            field_writes: HashMap::new(),
            local_caches: HashMap::new(),
            changed_endpoints: HashSet::new(),
            redirected_requests: HashSet::new(),
            files,
            by_path,
            providers,
            axios_default_base,
        };
        for (f, ix) in graph.files.iter().enumerate() {
            for &made in &ix.calls {
                if kind(made) != "NewExpression" {
                    continue;
                }
                let Some(write) = ix.parent(made).filter(|p| {
                    kind(p) == "AssignmentExpression"
                        && matches!(p["operator"].as_str(), Some("=" | "??=" | "||="))
                        && std::ptr::eq(&p["right"], made)
                }) else {
                    continue;
                };
                let reference = start(&write["left"]);
                if kind(&write["left"]) == "Identifier"
                    && let Some(&binding) = ix.file.bindings.get(&reference)
                    && ix.file.sole_write.get(&binding) == Some(&reference)
                    && ix.defs.get(&binding).is_some_and(|d| {
                        d.kind == "variable"
                            && (d.value.is_null()
                                || (kind(d.value) == "Literal" && d.value["value"].is_null()))
                    })
                {
                    graph.local_caches.insert((f, binding), made);
                }
            }
            for &access in &ix.accesses {
                if kind(unwrap(&access["object"])) != "ThisExpression" {
                    continue;
                }
                let Some(write) = assignment(ix, access) else {
                    continue;
                };
                let class = std::iter::successors(ix.parent(access), |n| ix.parent(n))
                    .find(|n| matches!(kind(n), "ClassDeclaration" | "ClassExpression"));
                if let Some(class) = class
                    && let Some(field) = ix
                        .members
                        .get(&(start(&class["id"]), prop(access).to_owned()))
                {
                    graph
                        .field_writes
                        .entry((f, *field))
                        .or_default()
                        .push(write);
                }
            }
        }
        for (f, ix) in graph.files.iter().enumerate() {
            for &access in &ix.accesses {
                if assignment(ix, access).is_some()
                    && let Origin::Product {
                        pkg, file, site, ..
                    } = graph.value(f, &access["object"])
                    && (prop(access).is_empty()
                        || crate::outbound::endpoint_options(&pkg)
                            .1
                            .contains(&prop(access)))
                {
                    graph.changed_endpoints.insert((file, site));
                }
            }
            for &call in &ix.calls {
                match graph.value(f, &call["callee"]) {
                    Origin::Global(method) if method == "Object.assign" => {
                        if let Origin::Product {
                            pkg, file, site, ..
                        } = graph.value(f, &call["arguments"][0])
                            && graph.provider(&pkg).is_some()
                            && crate::outbound::request_override(&pkg, call)
                        {
                            graph.changed_endpoints.insert((file, site));
                        }
                    }
                    // https://github.com/ActiveCampaign/postmark.js/blob/main/src/client/BaseClient.ts
                    Origin::Product {
                        pkg,
                        member,
                        file,
                        site,
                        ..
                    } if pkg == "postmark" && member == "setClientOptions" => {
                        graph.changed_endpoints.insert((file, site));
                    }
                    Origin::Product {
                        pkg, file, site, ..
                    } if graph.provider(&pkg).is_some()
                        && crate::outbound::request_override(&pkg, call) =>
                    {
                        graph.redirected_requests.insert((file, site));
                    }
                    _ => {}
                }
            }
        }
        graph
    }
    /// The catalogue provider of `package`.
    pub fn provider(&self, package: &str) -> Option<&'a str> {
        self.providers.provider(package)
    }
    fn exported(&self, f: usize, s: &str, n: &str, fuel: &mut u16) -> Target {
        if *fuel == 0 {
            return Target::Unknown;
        }
        *fuel -= 1;
        match self.files[f].modules.get(s) {
            Some(Module::External(pkg)) => Target::Ext(pkg.clone(), n.into()),
            Some(Module::File(path)) => {
                if n == "*" {
                    return Target::Space(path.clone());
                }
                if let Some(i) = self.by_path.get(path) {
                    return self.named(*i, n, fuel);
                }
                Target::Unknown
            }
            _ => Target::Unknown,
        }
    }
    fn named(&self, i: usize, n: &str, fuel: &mut u16) -> Target {
        if *fuel == 0 {
            return Target::Unknown;
        }
        *fuel -= 1;
        let ix = &self.files[i];
        match ix.exports.get(n) {
            Some(Export::Forward(s, a)) => self.exported(i, s, a, fuel),
            Some(Export::Local(b)) => {
                if let Some((s, a)) = ix.imported.get(b) {
                    return self.exported(i, s, a, fuel);
                }
                if let Some(d) = ix.defs.get(b) {
                    Target::Decl(
                        i,
                        *b,
                        if n == "default" {
                            "default".to_owned()
                        } else {
                            d.q.clone()
                        },
                    )
                } else {
                    Target::Unknown
                }
            }
            None if n != "default" => {
                let mut found = Target::Unknown;
                for s in &ix.stars {
                    let t = self.exported(i, s, n, fuel);
                    if t != Target::Unknown {
                        if found != Target::Unknown && found != t {
                            return Target::Unknown;
                        }
                        found = t
                    }
                }
                found
            }
            _ => Target::Unknown,
        }
    }
    pub fn import_key(&self, f: usize, s: &str, n: &str) -> String {
        match self.exported(f, s, n, &mut 128) {
            Target::Ext(p, _) => format!("ext:{p}"),
            Target::Space(p) => format!("repo:{p}"),
            Target::Decl(i, _, q) => format!("repo:{}#{q}", self.files[i].file.path),
            Target::Unknown => U.into(),
        }
    }
    pub fn export_def(&self, f: usize, n: &str) -> Option<(usize, usize)> {
        if let Target::Decl(i, b, _) = self.named(f, n, &mut 128) {
            Some((i, b))
        } else {
            None
        }
    }
    fn target_value(&self, t: Target, left: &mut u32) -> Origin {
        match t {
            Target::Decl(f, b, _) => self.definition(f, b, left),
            Target::Space(p) => self
                .by_path
                .get(&p)
                .copied()
                .map(Origin::Space)
                .unwrap_or(Origin::Unknown),
            Target::Ext(p, n) => Origin::Ext(p, if n == "*" { "".into() } else { n }),
            Target::Unknown => Origin::Unknown,
        }
    }
    fn definition(&self, f: usize, b: usize, left: &mut u32) -> Origin {
        let ix = &self.files[f];
        if ix.collections.contains(&b) {
            return Origin::Collection;
        }
        let Some(d) = ix.defs.get(&b) else {
            return Origin::Unknown;
        };
        if *left > 0
            && let Some(made) = self.local_caches.get(&(f, b))
        {
            let origin = self.eval(f, made, left);
            if matches!(&origin, Origin::Product {pkg,..} if self.provider(pkg).is_some()) {
                return origin;
            }
        }
        if *left == 0 || ix.file.reassigned.contains(&b) {
            return Origin::Unknown;
        }
        if d.kind == "property"
            && let Some(field) = ix
                .parent(d.site)
                .filter(|n| kind(n) == "PropertyDefinition")
            && let Some(ty) = client_type(&field["typeAnnotation"]["typeAnnotation"])
            && let Origin::Ext(pkg, factory) = self.eval(f, ty, left)
            && self.provider(&pkg).is_some()
        {
            let writes = self
                .field_writes
                .get(&(f, b))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let initial =
                d.value.is_null() || (kind(d.value) == "Literal" && d.value["value"].is_null());
            let value = match writes {
                [] => d.value,
                [write] if initial && write["operator"] == "=" => &write["right"],
                _ => &N::Null,
            };
            let origin = self.eval(f, value, left);
            if let Origin::Product {
                pkg: actual,
                factory: export,
                member,
                ..
            } = &origin
                && actual == &pkg
                && export == &factory
                && member.is_empty()
            {
                return origin;
            }
            // A field declaration identifies the client, but is not a construction.
            return Origin::Product {
                pkg,
                factory,
                member: String::new(),
                file: f,
                site: field as *const N as usize,
            };
        }
        if is_fn(d.value)
            || matches!(d.kind, "class" | "enum")
            || kind(d.value) == "ObjectExpression"
        {
            return Origin::Def(f, b);
        }
        let o = self.eval(f, d.value, left);
        if !d.field.is_empty() {
            self.member(o, d.field, left)
        } else {
            o
        }
    }
    fn member(&self, o: Origin, n: &str, left: &mut u32) -> Origin {
        if n.is_empty() || *left == 0 {
            return Origin::Unknown;
        }
        match o {
            Origin::Ext(pkg, export) => {
                // Zod exposes the same namespace as named z and as default.
                let name = if pkg == "zod" && export == "default" {
                    "z"
                } else {
                    &export
                };
                let path = joined(name, n);
                Origin::Ext(pkg, path)
            }
            Origin::Space(f) => self.target_value(self.named(f, n, &mut 128), left),
            Origin::Def(f, b) => self.files[f]
                .members
                .get(&(b, n.to_owned()))
                .map(|m| self.definition(f, *m, left))
                .unwrap_or(Origin::Unknown),
            Origin::Product {
                pkg,
                factory,
                member,
                file,
                site,
            } => Origin::Product {
                pkg,
                factory,
                member: joined(&member, n),
                file,
                site,
            },
            Origin::Global(g) => Origin::Global(joined(&g, n)),
            // Any other member, such as a client put on a request, is unknown.
            Origin::Collection if matches!(n, "headers" | "searchParams") => Origin::Collection,
            _ => Origin::Unknown,
        }
    }
    /// Includes local imports of a Drizzle database, table or operator.
    pub fn imports_drizzle(&self, f: usize) -> bool {
        self.files[f].imports.iter().any(|(_, spec, name)| {
            if is_drizzle(spec) {
                return true;
            }
            let target = self.exported(f, spec, name, &mut 128);
            matches!(self.target_value(target, &mut 72), Origin::Ext(pkg, _) | Origin::Product { pkg, .. }
                if is_drizzle(&pkg))
        })
    }

    /// Whether a file the value of `n` comes from imports a package `wanted`
    /// accepts: the file `n` is in, or one that declares it, the function that
    /// returned it or the call that passes it to a callback.
    pub fn comes_from(&self, f: usize, n: &N, wanted: fn(&str) -> bool) -> bool {
        self.trace(f, n, wanted, &mut 72)
    }
    fn trace(&self, f: usize, n: &N, wanted: fn(&str) -> bool, left: &mut u32) -> bool {
        if *left == 0 {
            return false;
        }
        *left -= 1;
        let ix = &self.files[f];
        if (ix.modules.values()).any(|m| matches!(m, Module::External(pkg) if wanted(pkg))) {
            return true;
        }
        let n = unwrap(n);
        match kind(n) {
            "MemberExpression" => self.trace(f, &n["object"], wanted, left),
            "CallExpression" | "NewExpression" => self.trace(f, &n["callee"], wanted, left),
            "Identifier" => {
                let Some(b) = ix.file.bindings.get(&start(n)) else {
                    return false;
                };
                if let Some((s, a)) = ix.imported.get(b) {
                    return match self.exported(f, s, a, &mut 128) {
                        Target::Decl(i, b, _) => {
                            self.trace(i, self.files[i].defs[&b].value, wanted, left)
                        }
                        Target::Space(p) => (self.by_path.get(&p))
                            .is_some_and(|i| self.trace(*i, &N::Null, wanted, left)),
                        _ => false,
                    };
                }
                if let Some(def) = ix.defs.get(b) {
                    return self.trace(f, def.value, wanted, left);
                }
                ix.callback_taker(n, *b)
                    .is_some_and(|call| self.trace(f, &call["callee"], wanted, left))
            }
            _ if is_fn(n) => {
                let mut results = vec![];
                if kind(&n["body"]) == "BlockStatement" {
                    returns(&n["body"], &mut results);
                } else {
                    results.push(&n["body"]);
                }
                (results.into_iter()).any(|result| self.trace(f, result, wanted, left))
            }
            _ => false,
        }
    }

    pub fn value(&self, f: usize, n: &N) -> Origin {
        self.eval(f, n, &mut 72)
    }
    fn eval(&self, f: usize, n: &N, left: &mut u32) -> Origin {
        if *left == 0 {
            return Origin::Unknown;
        }
        *left -= 1;
        let n = unwrap(n);
        let ix = &self.files[f];
        match kind(n) {
            "Identifier" => {
                let Some(&b) = ix.file.bindings.get(&start(n)) else {
                    return Origin::Global(name(n).into());
                };
                if let Some((s, a)) = ix.imported.get(&b) {
                    return self.target_value(self.exported(f, s, a, &mut 128), left);
                }
                self.definition(f, b, left)
            }
            "MetaProperty" if name(&n["meta"]) == "import" && name(&n["property"]) == "meta" => {
                Origin::Global("import.meta".into())
            }
            "ThisExpression" => {
                let mut p = ix.parent(n);
                while let Some(a) = p {
                    if kind(a) == "ClassDeclaration" {
                        return Origin::Def(f, start(&a["id"]));
                    }
                    p = ix.parent(a)
                }
                Origin::Unknown
            }
            "TSQualifiedName" => {
                let namespace = self.eval(f, &n["left"], left);
                self.member(namespace, name(&n["right"]), left)
            }
            "MemberExpression" => {
                let obj = self.eval(f, &n["object"], left);
                self.member(obj, prop(n), left)
            }
            "ImportExpression" => self.target_value(
                self.exported(f, name_literal(&n["source"]), "*", &mut 128),
                left,
            ),
            "CallExpression" if ix.is_require(n) => {
                let spec = name_literal(&n["arguments"][0]);
                let target = self.exported(f, spec, "*", &mut 128);
                if let Target::Space(p) = &target
                    && let Some(i) = self.by_path.get(p)
                    && self.files[*i].commonjs_default
                {
                    self.target_value(self.named(*i, "default", &mut 128), left)
                } else {
                    self.target_value(target, left)
                }
            }
            "NewExpression" | "CallExpression" => match self.eval(f, &n["callee"], left) {
                Origin::Global(name)
                    if kind(n) == "NewExpression"
                        && is_collection(name.strip_prefix("globalThis.").unwrap_or(&name)) =>
                {
                    Origin::Collection
                }
                Origin::Ext(pkg, factory) => Origin::Product {
                    pkg,
                    factory,
                    member: String::new(),
                    file: f,
                    site: n as *const N as usize,
                },
                Origin::Def(i, b) => {
                    let d = &self.files[i].defs[&b];
                    if d.kind == "class" && kind(n) == "NewExpression" {
                        return Origin::Def(i, b);
                    }
                    let body = &d.value["body"];
                    if !is_fn(d.value) {
                        return Origin::Unknown;
                    }
                    if kind(body) != "BlockStatement" {
                        return self.eval(i, body, left);
                    }
                    let mut ret = vec![];
                    returns(body, &mut ret);
                    let mut chosen = None;
                    for expr in ret {
                        let v = self.eval(i, expr, left);
                        if v == Origin::Unknown || chosen.as_ref().is_some_and(|o| o != &v) {
                            return Origin::Unknown;
                        }
                        chosen = Some(v);
                    }
                    chosen.unwrap_or(Origin::Unknown)
                }
                Origin::Product {
                    pkg,
                    factory,
                    member,
                    ..
                } if matches!(pkg.as_str(), "openai" | "@anthropic-ai/sdk")
                    && member == "withOptions" =>
                {
                    // Options are merged with an earlier client. The copied client's
                    // package is known, but this call is not a readable constructor.
                    Origin::Product {
                        pkg,
                        factory,
                        member: String::new(),
                        file: f,
                        site: n as *const N as usize,
                    }
                }
                Origin::Product {
                    pkg,
                    factory,
                    member,
                    ..
                } if pkg == "drizzle-orm/pg-core" && factory == "pgSchema" && member == "table" => {
                    Origin::Product {
                        pkg,
                        factory: "pgTable".into(),
                        member: String::new(),
                        file: f,
                        site: n as *const N as usize,
                    }
                }
                _ => Origin::Unknown,
            },
            "AssignmentExpression"
                if kind(&n["left"]) == "Identifier"
                    && ix
                        .file
                        .bindings
                        .get(&start(&n["left"]))
                        .is_some_and(|b| self.local_caches.contains_key(&(f, *b))) =>
            {
                self.eval(f, &n["left"], left)
            }
            "LogicalExpression" if n["operator"] == "??" || n["operator"] == "||" => {
                let a = self.eval(f, &n["left"], left);
                let b = self.eval(f, &n["right"], left);
                // The cached client may be held on globalThis (or Node's global).
                if a == b
                    || (matches!(a, Origin::Unknown | Origin::Global(_))
                        && kind(unwrap(&n["right"])) == "NewExpression"
                        && b.prisma_member() == Some(""))
                {
                    b
                } else if let Origin::Product {
                    pkg,
                    factory,
                    member,
                    file,
                    ..
                } = b
                    && kind(unwrap(&n["right"])) == "NewExpression"
                    && self.provider(&pkg).is_some()
                {
                    // The cache can supply a different construction. Keep the package
                    // for coverage, but the logical expression has no known endpoint.
                    Origin::Product {
                        pkg,
                        factory,
                        member,
                        file,
                        site: n as *const N as usize,
                    }
                } else {
                    Origin::Unknown
                }
            }
            _ => Origin::Unknown,
        }
    }

    pub fn edge(&self, f: usize, c: &N) -> Option<String> {
        match self.value(f, c) {
            Origin::Ext(p, n) if !n.is_empty() => Some(format!("ext:{p}#{n}")),
            Origin::Def(i, b)
                if matches!(self.files[i].defs[&b].kind, "function" | "method" | "class") =>
            {
                Some(format!(
                    "repo:{}#{}",
                    self.files[i].file.path, self.files[i].defs[&b].q
                ))
            }
            Origin::Global(_) | Origin::Product { .. } | Origin::Space(_) => None,
            _ => {
                // A callable stored in a declared variable has a declaration in the repo
                // even when Oxc cannot infer the implementation returned by its initializer.
                if kind(c) == "Identifier"
                    && let Some(&b) = self.files[f].file.bindings.get(&start(c))
                {
                    let ix = &self.files[f];
                    let dest = if let Some((s, n)) = ix.imported.get(&b) {
                        match self.exported(f, s, n, &mut 128) {
                            Target::Decl(i, b, _) => Some((i, b)),
                            _ => None,
                        }
                    } else {
                        Some((f, b))
                    };
                    if let Some((i, b)) = dest
                        && let Some(d) = self.files[i].defs.get(&b)
                        && !self.files[i].file.reassigned.contains(&b)
                        && d.field.is_empty()
                        && matches!(kind(d.value), "CallExpression" | "MemberExpression")
                    {
                        return Some(format!("repo:{}#{}", self.files[i].file.path, d.q));
                    }
                }
                Some(U.into())
            }
        }
    }
}
fn returns<'a>(n: &'a N, out: &mut Vec<&'a N>) {
    if kind(n) == "ReturnStatement" {
        out.push(&n["argument"])
    } else if !is_fn(n) && kind(n) != "ClassDeclaration" {
        children(n, |c| returns(c, out))
    }
}

/// Whether the file assigns `<client>.defaults.baseURL` or `<client>.defaults`,
/// or passes `<client>.defaults` first to a call, which may write into it
/// (`Object.assign(axios.defaults, { baseURL })`, a merge helper). The client
/// is not resolved: any such write counts, through TypeScript expression
/// wrappers (`as`, `satisfies`, `!`, `<T>`, parentheses) too.
fn assigns_default_base(ix: &Index) -> bool {
    ix.accesses.iter().any(|m| {
        // The access with the wrappers around it, and the node holding that.
        let (mut outer, mut holder): (&N, Option<&N>) =
            (*m, ix.parents.get(&(*m as *const N as usize)).copied());
        while let Some(wrapper) = holder.filter(|h| {
            matches!(
                kind(h),
                "TSAsExpression"
                    | "TSSatisfiesExpression"
                    | "TSNonNullExpression"
                    | "TSTypeAssertion"
                    | "ParenthesizedExpression"
            )
        }) {
            outer = wrapper;
            holder = ix.parents.get(&(wrapper as *const N as usize)).copied();
        }
        let assigned = holder.is_some_and(|holder| {
            kind(holder) == "AssignmentExpression" && std::ptr::eq(&holder["left"], outer)
        });
        match prop(m) {
            "defaults" => {
                assigned
                    || holder.is_some_and(|holder| {
                        kind(holder) == "CallExpression"
                            && items(&holder["arguments"])
                                .first()
                                .is_some_and(|first| std::ptr::eq(first, outer))
                    })
            }
            "baseURL" => {
                let object = unwrap(&m["object"]);
                assigned && kind(object) == "MemberExpression" && prop(object) == "defaults"
            }
            _ => false,
        }
    })
}

fn assignment<'a>(ix: &Index<'a>, node: &N) -> Option<&'a N> {
    let mut parent = ix.parent(node)?;
    while std::ptr::eq(unwrap(parent), node) {
        parent = ix.parent(parent)?;
    }
    (kind(parent) == "AssignmentExpression" && std::ptr::eq(unwrap(&parent["left"]), node))
        .then_some(parent)
}

/// Exactly one named type, optionally unioned with null or undefined.
fn client_type(ty: &N) -> Option<&N> {
    if kind(ty) == "TSUnionType" {
        let mut types = items(&ty["types"])
            .iter()
            .filter(|t| !matches!(kind(t), "TSNullKeyword" | "TSUndefinedKeyword"));
        let first = types.next()?;
        return if types.next().is_none() {
            client_type(first)
        } else {
            None
        };
    }
    (kind(ty) == "TSTypeReference"
        && matches!(kind(&ty["typeName"]), "Identifier" | "TSQualifiedName"))
    .then_some(&ty["typeName"])
}
