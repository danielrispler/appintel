use crate::{ast::*, index::*, modules::Module};
use appintel_model::ProviderPackages;
use std::collections::HashMap;
pub const U: &str = "unresolved";
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Def(usize, usize),
    Space(usize),
    Ext(String, String),
    Global(String),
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
#[derive(Clone, PartialEq, Eq)]
enum Target {
    Decl(usize, usize, String),
    Space(String),
    Ext(String, String),
    Unknown,
}
pub struct Graph<'a> {
    pub files: Vec<Index<'a>>,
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
        Self {
            files,
            by_path,
            providers,
            axios_default_base,
        }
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
        if ix.collection_params.contains(&b) && !ix.file.reassigned.contains(&b) {
            return Origin::Collection;
        }
        let Some(d) = ix.defs.get(&b) else {
            return Origin::Unknown;
        };
        if *left == 0 || ix.file.reassigned.contains(&b) {
            return Origin::Unknown;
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
            _ => Origin::Unknown,
        }
    }
    /// Includes local imports of a Drizzle database, table or operator.
    pub fn imports_drizzle(&self, f: usize) -> bool {
        self.files[f].imports.iter().any(|(_, spec, name)| {
            if *spec == "drizzle-orm" || spec.starts_with("drizzle-orm/") {
                return true;
            }
            let target = self.exported(f, spec, name, &mut 128);
            matches!(self.target_value(target, &mut 72), Origin::Ext(pkg, _) | Origin::Product { pkg, .. }
                if pkg == "drizzle-orm" || pkg.starts_with("drizzle-orm/"))
        })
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
            "LogicalExpression" if n["operator"] == "??" || n["operator"] == "||" => {
                let a = self.eval(f, &n["left"], left);
                let b = self.eval(f, &n["right"], left);
                // The cached client may be held on globalThis (or Node's global).
                if a == b
                    || (matches!(a, Origin::Unknown | Origin::Global(_))
                        && kind(unwrap(&n["right"])) == "NewExpression"
                        && matches!(&b, Origin::Product { pkg, factory, member, .. }
                        if pkg == "@prisma/client" && factory == "PrismaClient" && member.is_empty()))
                {
                    b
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
