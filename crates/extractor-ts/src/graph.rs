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
    /// Writes to each field of a class or object, keyed by file and
    /// declaration: the assignment `this.field = …` in its own class, or null
    /// for any other write.
    field_writes: HashMap<(usize, usize), Vec<&'a N>>,
    /// Variables whose only write constructs a client, with the construction
    /// and whether the variable is empty until then.
    local_caches: HashMap<(usize, usize), (&'a N, bool)>,
    /// Constructions, by file and site, of clients with a call that overrides
    /// the endpoint for that request. Their region may not be that call's.
    pub redirected_requests: HashSet<(usize, usize)>,
    /// Constructions, by file and site, of clients whose endpoint may change
    /// after construction.
    pub changed_endpoints: HashSet<(usize, usize)>,
    /// The endpoint every `init` call of a Sentry package gives, else
    /// `unresolved`. Module-level captures use it.
    pub sentry_endpoint: N,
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
            sentry_endpoint: N::from(U),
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
                    && let Some(def) = ix.defs.get(&binding).filter(|d| d.kind == "variable")
                {
                    let empty = empty_variable(ix, def.site);
                    graph.local_caches.insert((f, binding), (made, empty));
                }
            }
        }
        graph.field_writes = graph.writes();
        let mut sentry = vec![];
        for (f, ix) in graph.files.iter().enumerate() {
            for &access in &ix.accesses {
                if written(ix, access)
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
                            && crate::outbound::assigns_endpoint(&pkg, call)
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
                        pkg,
                        member,
                        file,
                        site,
                        ..
                    } if graph.provider(&pkg).is_some()
                        && crate::outbound::request_override(&pkg, &member, call) =>
                    {
                        graph.redirected_requests.insert((file, site));
                    }
                    Origin::Ext(pkg, export)
                        if graph.provider(&pkg) == Some("sentry")
                            && matches!(export.as_str(), "init" | "default.init") =>
                    {
                        let endpoint =
                            crate::outbound::constructor_endpoint(&graph, f, &pkg, &export, call);
                        sentry.push(endpoint);
                    }
                    _ => {}
                }
            }
        }
        if let [first, rest @ ..] = sentry.as_slice()
            && rest.iter().all(|endpoint| endpoint == first)
        {
            graph.sentry_endpoint = first.clone();
        }
        graph
    }
    /// The writes to every field, by [`Self::field_writes`]'s rule. A write to
    /// an inherited field counts for each ancestor that declares it. A write
    /// through an object that cannot be resolved counts for every field of that
    /// name.
    fn writes(&self) -> HashMap<(usize, usize), Vec<&'a N>> {
        // The object written to, the member (none when it is not known) and the assignment.
        let mut found: Vec<(Origin, Option<String>, &'a N)> = vec![];
        for (f, ix) in self.files.iter().enumerate() {
            for &access in &ix.accesses {
                if !written(ix, access) {
                    continue;
                }
                let object = self.value(f, &access["object"]);
                found.push(match prop(access) {
                    "" => (object, None, &N::Null),
                    name => (
                        object,
                        Some(member_name(&access["property"], name)),
                        assignment(ix, access)
                            .filter(|_| kind(unwrap(&access["object"])) == "ThisExpression")
                            .unwrap_or(&N::Null),
                    ),
                });
            }
            for &call in &ix.calls {
                if prop(&call["callee"]) != "assign"
                    || self.value(f, &call["callee"]) != Origin::Global("Object.assign".into())
                {
                    continue;
                }
                let target = unwrap(&call["arguments"][0]);
                if kind(target) == "ObjectExpression" {
                    continue;
                }
                let target = self.value(f, target);
                for source in items(&call["arguments"]).iter().skip(1).map(unwrap) {
                    for p in items(&source["properties"]) {
                        let key = (kind(p) == "Property" && p["computed"] != true)
                            .then(|| name(&p["key"]).to_owned());
                        found.push((target.clone(), key, &N::Null));
                    }
                    if kind(source) != "ObjectExpression" {
                        found.push((target.clone(), None, &N::Null));
                    }
                }
            }
            // A subclass's own member replaces the field it inherits.
            for (owner, name) in ix.members.keys() {
                if let Some(class) = ix.defs.get(owner)
                    && let base @ Origin::Def(..) = self.value(f, &class.value["superClass"])
                {
                    found.push((base, Some(name.clone()), &N::Null));
                }
            }
        }
        let mut writes: HashMap<_, Vec<_>> = HashMap::new();
        let mut unplaced = HashSet::new();
        for (object, name, write) in found {
            let (f, b) = match object {
                Origin::Def(f, b) => (f, b),
                Origin::Unknown => {
                    unplaced.extend(name);
                    continue;
                }
                _ => continue,
            };
            let mut classes = vec![(f, b)];
            while let Some(&(f, b)) = classes.last()
                && let Some(class) = self.files[f].defs.get(&b)
                && let Origin::Def(i, base) = self.value(f, &class.value["superClass"])
                && !classes.contains(&(i, base))
            {
                classes.push((i, base));
            }
            for (depth, (f, b)) in classes.into_iter().enumerate() {
                let members = &self.files[f].members;
                let fields: Vec<_> = match &name {
                    Some(name) => members.get(&(b, name.clone())).into_iter().collect(),
                    None => (members.iter().filter(|((owner, _), _)| *owner == b))
                        .map(|(_, field)| field)
                        .collect(),
                };
                for &field in fields {
                    let write = if depth == 0 { write } else { &N::Null };
                    writes.entry((f, field)).or_default().push(write);
                }
            }
        }
        for (f, ix) in self.files.iter().enumerate() {
            for ((_, name), &field) in &ix.members {
                // A parameter property holds whatever the caller passes.
                let parameter =
                    (ix.defs.get(&field).and_then(|d| ix.parent(d.site))).is_some_and(|p| {
                        matches!(kind(p), "TSParameterProperty" | "AssignmentPattern")
                    });
                if parameter || unplaced.contains(name) {
                    writes.entry((f, field)).or_default().push(&N::Null);
                }
            }
        }
        writes
    }
    /// Whether `origin` is a client of a catalogue package, or a member of one.
    fn catalogue_client(&self, origin: &Origin) -> bool {
        matches!(origin, Origin::Product { pkg, .. } if self.provider(pkg).is_some())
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
            && let Some(&(made, empty)) = self.local_caches.get(&(f, b))
        {
            let origin = self.eval(f, made, left);
            if self.catalogue_client(&origin) {
                return if empty {
                    origin
                } else {
                    not_constructed(origin, f, d.site)
                };
            }
        }
        if *left == 0 || ix.file.reassigned.contains(&b) {
            return Origin::Unknown;
        }
        if d.kind == "property" {
            let writes = self
                .field_writes
                .get(&(f, b))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let declared = (ix.parent(d.site))
                .filter(|n| kind(n) == "PropertyDefinition")
                .unwrap_or(d.site);
            if let Some(ty) = client_type(&declared["typeAnnotation"]["typeAnnotation"])
                && let Origin::Ext(pkg, factory) = self.eval(f, ty, left)
                && self.provider(&pkg).is_some()
            {
                let value = match writes {
                    [] => d.value,
                    [write] if is_empty(d.value) && write["operator"] == "=" => &write["right"],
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
                    site: d.site as *const N as usize,
                };
            }
        }
        if is_fn(d.value)
            || matches!(d.kind, "class" | "enum")
            || kind(d.value) == "ObjectExpression"
        {
            return Origin::Def(f, b);
        }
        let o = self.eval(f, d.value, left);
        if self.field_writes.contains_key(&(f, b)) && self.catalogue_client(&o) {
            not_constructed(o, f, d.site)
        } else if !d.field.is_empty() {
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
                .map(|m| {
                    let origin = self.definition(f, *m, left);
                    let Some(twin) = self.files[f].twins.get(m) else {
                        return origin;
                    };
                    // Which of the two is meant is not known.
                    [origin.clone(), self.definition(f, *twin, left)]
                        .into_iter()
                        .find(|o| self.catalogue_client(o))
                        .map_or(origin, |o| {
                            not_constructed(o, f, self.files[f].defs[m].site)
                        })
                })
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
                    if kind(a) == "ClassExpression" {
                        return Origin::Unknown;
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
                self.member(obj, &member_name(&n["property"], prop(n)), left)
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
                if matches!(self.files[i].defs[&b].kind, "function" | "method" | "class")
                    && !self.files[i].defs[&b].q.is_empty() =>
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
                        && !d.q.is_empty()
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

/// Whether a variable named at `id` is declared alone, with no value but null
/// or undefined, and not in the head of a loop.
fn empty_variable(ix: &Index, id: &N) -> bool {
    (ix.parent(id)).is_some_and(|d| {
        kind(d) == "VariableDeclarator"
            && is_empty(&d["init"])
            && ix
                .parent(d)
                .and_then(|list| ix.parent(list))
                .is_some_and(|p| {
                    !matches!(
                        kind(p),
                        "ForStatement" | "ForInStatement" | "ForOfStatement"
                    )
                })
    })
}

/// No value, `null` or `undefined`.
fn is_empty(value: &N) -> bool {
    value.is_null()
        || value["raw"] == "null"
        || (kind(value), name(value)) == ("Identifier", "undefined")
}

/// The client `origin`, located at a declaration in place of its construction,
/// so its endpoint is unresolved.
fn not_constructed(origin: Origin, f: usize, declaration: &N) -> Origin {
    match origin {
        Origin::Product {
            pkg,
            factory,
            member,
            ..
        } => Origin::Product {
            pkg,
            factory,
            member,
            file: f,
            site: declaration as *const N as usize,
        },
        other => other,
    }
}

/// Whether `node` is written: assigned, or a target in a destructuring
/// pattern or a loop head.
fn written(ix: &Index, node: &N) -> bool {
    let mut node = node;
    while let Some(parent) = ix.parent(node) {
        let target = match kind(parent) {
            "AssignmentExpression" | "ForOfStatement" | "ForInStatement" => {
                return std::ptr::eq(&parent["left"], node);
            }
            "AssignmentPattern" => &parent["left"],
            "Property" => &parent["value"],
            "ArrayPattern" | "ObjectPattern" | "RestElement" => node,
            _ if std::ptr::eq(unwrap(parent), unwrap(node)) => node,
            _ => return false,
        };
        if !std::ptr::eq(target, node) {
            return false;
        }
        node = parent;
    }
    false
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
