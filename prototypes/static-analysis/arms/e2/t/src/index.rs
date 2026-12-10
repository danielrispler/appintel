use crate::syntax::*;
use oxc_resolver::{ResolveOptions, ResolverGeneric, Restriction, TsconfigDiscovery};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use tree_sitter::{Query, QueryCursor, StreamingIterator};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    External(String, String),
    Local(usize, String, String),
    Namespace(usize),
    Unknown,
}
use Target::*;
#[derive(Clone, Debug)]
enum Binding {
    Def(String),
    Import(String, String),
    Shadow,
}
#[derive(Clone)]
struct Entry {
    start: usize,
    end: usize,
    binding: Binding,
}
pub struct Module<'a> {
    pub s: &'a Source,
    pub sites: Vec<N<'a>>,
    pub defs: BTreeMap<String, N<'a>>,
    bindings: HashMap<String, Vec<Entry>>,
    exports: BTreeMap<String, Binding>,
    commonjs_default: bool,
    stars: Vec<String>,
    pub imports: Vec<(N<'a>, String, String)>,
    pub exported: Vec<(N<'a>, String, String)>,
    pub decls: Vec<Value>,
}
fn scope(n: N) -> (usize, usize) {
    let mut a = parents(n);
    let p = if matches!(n.kind(), "required_parameter" | "optional_parameter") {
        a.find(|p| function(*p) || p.kind() == "method_signature")
    } else {
        a.find(|p| {
            matches!(
                p.kind(),
                "program" | "statement_block" | "for_statement" | "for_in_statement" | "class_body"
            )
        })
    };
    p.map(|p| (p.start_byte(), p.end_byte()))
        .unwrap_or((0, usize::MAX))
}
fn decl_kind(n: N) -> Option<&'static str> {
    Some(match n.kind() {
        "function_declaration" | "generator_function_declaration" | "function_signature" => {
            "function"
        }
        "variable_declarator" if field(n, "value").is_some_and(function) => "function",
        "variable_declarator" => "variable",
        "class_declaration" | "abstract_class_declaration" => "class",
        "interface_declaration" => "interface",
        "internal_module" => "namespace",
        "type_alias_declaration" => "type",
        "enum_declaration" => "enum",
        "method_definition" | "method_signature" => "method",
        "public_field_definition" => "field",
        "pair" if field(n, "value").is_some_and(function) => "method",
        _ => return None,
    })
}
fn bound_names(n: N) -> Vec<N> {
    match n.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => vec![n],
        "pair_pattern" => field(n, "value").map(bound_names).unwrap_or_default(),
        "assignment_pattern" | "object_assignment_pattern" => {
            field(n, "left").map(bound_names).unwrap_or_default()
        }
        "rest_pattern" | "array_pattern" | "object_pattern" => {
            kids(n).flat_map(bound_names).collect()
        }
        _ => vec![],
    }
}
impl<'a> Module<'a> {
    fn bind(&mut self, n: N, owner: N, b: Binding) {
        let (start, end) = scope(owner);
        self.bindings
            .entry(self.s.t(n).into())
            .or_default()
            .push(Entry {
                start,
                end,
                binding: b,
            });
    }
    fn binding(&self, k: &str, at: usize) -> Option<&Binding> {
        self.bindings
            .get(k)?
            .iter()
            .filter(|b| b.start <= at && at <= b.end)
            .min_by_key(|b| b.end - b.start)
            .map(|b| &b.binding)
    }
    fn import(&mut self, local: N<'a>, spec: &str, key: &str, stmt: N) {
        self.imports.push((local, spec.into(), key.into()));
        self.bind(local, stmt, Binding::Import(spec.into(), key.into()));
    }
    pub fn new(s: &'a Source, q: &Query, repo: &str) -> Self {
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(q, s.tree.root_node(), s.code.as_bytes());
        let mut sites = vec![];
        while let Some(m) = matches.next() {
            sites.push(m.captures()[0].node);
        }
        let mut m = Self {
            s,
            sites: vec![],
            defs: BTreeMap::new(),
            bindings: HashMap::new(),
            exports: BTreeMap::new(),
            commonjs_default: false,
            stars: vec![],
            imports: vec![],
            exported: vec![],
            decls: vec![],
        };
        for &n in &sites {
            match n.kind() {
                "import_statement" => {
                    if let Some(src) = field(n, "source") {
                        let spec = s.lit(src).unwrap_or("");
                        let clause = kids(n).find(|x| x.kind() == "import_clause");
                        if let Some(cl) = clause {
                            for c in kids(cl) {
                                match c.kind() {
                                    "identifier" => m.import(c, spec, "default", n),
                                    "namespace_import" => {
                                        if let Some(k) = kids(c).last() {
                                            m.import(k, spec, "*", n)
                                        }
                                    }
                                    "named_imports" => {
                                        for x in kids(c) {
                                            if let Some(k) = name(x) {
                                                m.import(
                                                    field(x, "alias").unwrap_or(k),
                                                    spec,
                                                    s.t(k),
                                                    n,
                                                )
                                            }
                                        }
                                    }
                                    _ => (),
                                }
                            }
                        } else {
                            m.imports.push((src, spec.into(), "*".into()));
                        }
                    }
                }
                "export_statement" => {
                    let spec = field(n, "source").and_then(|x| s.lit(x));
                    if let Some(cl) = kids(n).find(|x| x.kind() == "export_clause") {
                        for x in kids(cl) {
                            if let Some(k) = name(x) {
                                let alias = field(x, "alias").unwrap_or(k);
                                let b = spec
                                    .map(|v| Binding::Import(v.into(), s.t(k).into()))
                                    .unwrap_or_else(|| Binding::Def(s.t(k).into()));
                                m.exports.insert(s.t(alias).into(), b);
                                m.exported.push((alias, s.t(alias).into(), s.t(k).into()));
                            }
                        }
                    } else if let Some(spec) = spec {
                        if let Some(ns) = kids(n)
                            .find(|x| x.kind() == "namespace_export")
                            .and_then(|x| x.named_child(0))
                        {
                            m.exports
                                .insert(s.t(ns).into(), Binding::Import(spec.into(), "*".into()));
                        } else {
                            m.stars.push(spec.into())
                        }
                    } else if let Some(v) = field(n, "value") {
                        let default_token = (0..n.child_count())
                            .filter_map(|i| n.child(i))
                            .find(|v| v.kind() == "default");
                        if let Some(token) = default_token {
                            m.exported.push((
                                token,
                                "default".into(),
                                if v.kind() == "identifier" {
                                    s.t(v)
                                } else {
                                    "default"
                                }
                                .into(),
                            ));
                        }
                        if v.kind() == "identifier" {
                            m.exports
                                .insert("default".into(), Binding::Def(s.t(v).into()));
                        } else {
                            m.defs.insert("default".into(), v);
                            m.exports
                                .insert("default".into(), Binding::Def("default".into()));
                            m.decls.push(json!({"repo":repo,"span":s.span(v),"qualified_name":"default","kind":if v.kind()=="class"{"class"}else if function(v){"function"}else{"variable"},"receiver":"","decl_role":"implementation"}));
                        }
                    }
                }
                "call_expression" => {
                    if let Some(fun) = callee(n)
                        && matches!(s.t(fun), "require" | "import")
                        && let Some(a) = arg(n, 0)
                    {
                        let spec = s.lit(a).unwrap_or("unresolved");
                        m.imports.push((a, spec.into(), "*".into()));
                        let init = parents(n).find(|x| {
                            x.kind() != "await_expression" && x.kind() != "parenthesized_expression"
                        });
                        if let Some(d) = init.filter(|x| x.kind() == "variable_declarator")
                            && let Some(pat) = name(d)
                        {
                            for k in bound_names(pat) {
                                let key = if pat.kind() == "identifier" {
                                    if s.t(fun) == "require" {
                                        "<commonjs>"
                                    } else {
                                        "*"
                                    }
                                } else if k.parent().is_some_and(|x| x.kind() == "pair_pattern") {
                                    s.t(field(k.parent().unwrap(), "key").unwrap())
                                } else {
                                    s.t(k)
                                };
                                // This binding replaces the variable/deconstruction placeholder.
                                if let Some(v) = m.bindings.get_mut(s.t(k)) {
                                    let (a, b) = scope(d);
                                    v.retain(|e| e.start != a || e.end != b);
                                }
                                m.bind(k, d, Binding::Import(spec.into(), key.into()));
                            }
                        }
                    }
                }
                "assignment_expression" => {
                    if let (Some(l), Some(r)) = (field(n, "left"), field(n, "right")) {
                        let p = s.path_parts(l);
                        let key = match p.as_slice() {
                            ["module", "exports"] => {
                                m.commonjs_default = true;
                                Some("default")
                            }
                            ["exports", k] | ["module", "exports", k] => Some(*k),
                            _ => None,
                        };
                        if let Some(k) = key {
                            let local = if r.kind() == "identifier" { s.t(r) } else { k };
                            if r.kind() != "identifier" {
                                m.defs.insert(local.into(), r);
                            }
                            m.exports.insert(k.into(), Binding::Def(local.into()));
                        }
                    }
                }
                "arrow_function" => {
                    if let Some(k) = field(n, "parameter") {
                        m.bindings.entry(s.t(k).into()).or_default().push(Entry {
                            start: n.start_byte(),
                            end: n.end_byte(),
                            binding: Binding::Shadow,
                        })
                    }
                }
                "required_parameter" | "optional_parameter" => {
                    if let Some(p) = field(n, "pattern").or_else(|| name(n)) {
                        for k in bound_names(p) {
                            m.bind(k, n, Binding::Shadow)
                        }
                    }
                }
                _ => (),
            }
            if let Some(kind) = decl_kind(n)
                && let Some(k) = name(n)
            {
                if !matches!(
                    k.kind(),
                    "identifier"
                        | "property_identifier"
                        | "private_property_identifier"
                        | "type_identifier"
                ) {
                    for b in bound_names(k) {
                        let leaf = s.t(b);
                        let qual = s.qualified(n, leaf);
                        m.bind(b, n, Binding::Def(qual.clone()));
                        m.defs.insert(qual.clone(), b);
                        m.decls.push(json!({"repo":repo,"span":s.span(b),"qualified_name":qual,"kind":"variable","receiver":"","decl_role":"implementation"}));
                        if n.parent()
                            .and_then(|x| x.parent())
                            .is_some_and(|x| x.kind() == "export_statement")
                        {
                            m.exports.insert(leaf.into(), Binding::Def(qual));
                        }
                    }
                    continue;
                }
                let leaf = s.t(k);
                let qual = s.qualified(n, leaf);
                let overload = n.kind() == "function_signature"
                    || n.kind() == "method_signature"
                        && parents(n).any(|x| {
                            x.kind() == "class_body"
                                && x.parent().is_some_and(|v| v.kind() == "class_declaration")
                        });
                let role = if overload {
                    "overload_signature"
                } else if matches!(kind, "interface" | "type" | "namespace")
                    || n.kind() == "method_signature"
                {
                    "declaration"
                } else {
                    "implementation"
                };
                let receiver = if matches!(kind, "method" | "field") {
                    qual.rsplit_once('.').map(|p| p.0).unwrap_or("")
                } else {
                    ""
                };
                m.decls.push(json!({"repo":repo,"span":s.span(k),"qualified_name":qual,"kind":kind,"receiver":receiver,"decl_role":role}));
                if !overload || !m.defs.contains_key(&qual) {
                    m.defs.insert(qual.clone(), n);
                }
                if !matches!(kind, "field" | "method") {
                    m.bind(k, n, Binding::Def(qual.clone()));
                }
                let direct = n.parent().and_then(|p| {
                    if matches!(p.kind(), "lexical_declaration" | "variable_declaration") {
                        p.parent()
                    } else {
                        Some(p)
                    }
                });
                if let Some(e) = direct.filter(|p| p.kind() == "export_statement") {
                    let default = (0..e.child_count())
                        .any(|i| e.child(i).is_some_and(|x| x.kind() == "default"));
                    let key = if default { "default" } else { leaf };
                    m.exports.insert(key.into(), Binding::Def(qual.clone()));
                    m.exported.push((k, key.into(), qual));
                }
            }
        }
        m.sites = sites;
        m
    }
}
pub struct Project<'a> {
    pub modules: Vec<Module<'a>>,
    pub models: HashMap<String, String>,
    resolved: HashMap<(usize, String), Target>,
}
fn strings(s: &[&str]) -> Vec<String> {
    s.iter().map(|v| v.to_string()).collect()
}
fn workspace_dirs(root: &Path, metadata: &[String]) -> HashSet<PathBuf> {
    let mut patterns = Vec::new();
    let mut dirs = Vec::new();
    for rel in metadata {
        let p = root.join(rel);
        let dir = p.parent().unwrap();
        let mut raw = vec![];
        if p.file_name().is_some_and(|x| x == "package.json") {
            dirs.push(dir.to_owned());
            if let Some(v) = fs::read(&p)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            {
                let w = &v["workspaces"];
                if let Some(ws) = w.as_array().or_else(|| w["packages"].as_array()) {
                    raw.extend(ws.iter().filter_map(Value::as_str).map(str::to_owned));
                }
            }
        } else if p.file_name().is_some_and(|x| x == "pnpm-workspace.yaml")
            && let Ok(yaml) = fs::read_to_string(p.as_path())
        {
            let mut listed = false;
            for line in yaml.lines() {
                let trim = line.trim();
                if trim.is_empty() || trim.starts_with('#') {
                    continue;
                }
                if let Some(item) = trim.strip_prefix("- ")
                    && listed
                {
                    raw.push(item.trim().trim_matches(['\'', '"']).into())
                } else {
                    listed = trim == "packages:";
                }
            }
        }
        if !raw.is_empty() {
            patterns.push((dir.to_owned(), raw));
        }
    }
    dirs.into_iter()
        .filter(|dir| {
            patterns.iter().any(|(base, rules)| {
                let Ok(rel) = dir.strip_prefix(base) else {
                    return false;
                };
                let mut included = false;
                for s in rules {
                    let glob = s.trim_start_matches('!').trim_start_matches("./");
                    if glob::Pattern::new(glob).is_ok_and(|p| {
                        p.matches_path_with(
                            rel,
                            glob::MatchOptions {
                                require_literal_separator: true,
                                ..Default::default()
                            },
                        )
                    }) {
                        included = !s.starts_with('!')
                    }
                }
                included
            })
        })
        .collect()
}
impl<'a> Project<'a> {
    pub fn new(
        root: &Path,
        modules: Vec<Module<'a>>,
        metadata: &[String],
        inventory: &[String],
    ) -> Self {
        let workspaces = workspace_dirs(root, metadata);
        let mut models = HashMap::new();
        let mut packages: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for path in metadata {
            let p = root.join(path);
            if p.extension().is_some_and(|x| x == "prisma") {
                if let Ok(schema) = fs::read_to_string(&p) {
                    for line in schema.lines() {
                        let mut it = line.split_whitespace();
                        if it.next() == Some("model")
                            && let Some(n) = it.next()
                            && let Some(c) = n.chars().next()
                        {
                            models.insert(
                                format!("{}{}", c.to_lowercase(), &n[c.len_utf8()..]),
                                n.into(),
                            );
                        }
                    }
                }
            } else if workspaces.contains(p.parent().unwrap())
                && p.file_name().is_some_and(|x| x == "package.json")
                && let Ok(data) = fs::read(&p)
                && let Ok(v) = serde_json::from_slice::<Value>(&data)
                && let Some(n) = v["name"].as_str()
            {
                packages
                    .entry(n.into())
                    .or_default()
                    .push(p.parent().unwrap().into());
            }
        }
        let opts = ResolveOptions {
            cwd: Some(root.into()),
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: strings(&[
                ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json",
            ]),
            extension_alias: vec![
                (".js".into(), strings(&[".ts", ".tsx", ".js"])),
                (".mjs".into(), strings(&[".mts", ".mjs"])),
                (".cjs".into(), strings(&[".cts", ".cjs"])),
            ],
            condition_names: strings(&["import", "node", "default"]),
            main_fields: strings(&["source", "module", "main", "types"]),
            modules: vec![],
            node_path: false,
            restrictions: vec![Restriction::Path(root.into())],
            allow_package_exports_in_directory_resolve: true,
            ..Default::default()
        };
        let resolver = ResolverGeneric::new_with_file_system(
            crate::filesystem::Checkout::from_files(root, inventory),
            opts,
        );
        let ids: HashMap<_, _> = modules
            .iter()
            .enumerate()
            .map(|(i, m)| (root.join(&m.s.path), i))
            .collect();
        let mut resolved = HashMap::new();
        for (i, m) in modules.iter().enumerate() {
            let mut specs: HashSet<&str> = m.imports.iter().map(|x| x.1.as_str()).collect();
            specs.extend(m.stars.iter().map(String::as_str));
            for b in m.exports.values() {
                if let Binding::Import(s, _) = b {
                    specs.insert(s);
                }
            }
            let importer = root.join(&m.s.path);
            let cfg = resolver.find_tsconfig(&importer).ok().flatten();
            for spec in specs {
                let alias = cfg
                    .as_ref()
                    .and_then(|c| c.compiler_options.paths.as_ref())
                    .is_some_and(|paths| {
                        paths.keys().any(|k| {
                            k == spec
                                || k.split_once('*')
                                    .is_some_and(|(a, b)| spec.starts_with(a) && spec.ends_with(b))
                        })
                    });
                let mut result = resolver.resolve_file(&importer, spec).ok();
                let pkg = spec
                    .split('/')
                    .take(if spec.starts_with('@') { 2 } else { 1 })
                    .collect::<Vec<_>>()
                    .join("/");
                let local_pkg = packages.get(&pkg);
                if result.is_none()
                    && let Some(dirs) = local_pkg
                    && let [dir] = dirs.as_slice()
                {
                    result = resolver
                        .resolve_file(dir.join("package.json"), spec)
                        .ok()
                        .or_else(|| {
                            let sub = spec.strip_prefix(&pkg)?.trim_start_matches('/');
                            resolver
                                .resolve(
                                    dir,
                                    if sub.is_empty() {
                                        ".".into()
                                    } else {
                                        format!("./{sub}")
                                    }
                                    .as_str(),
                                )
                                .ok()
                        });
                }
                let t = if let Some(r) = result {
                    ids.get(r.path()).map(|j| Namespace(*j)).unwrap_or(Unknown)
                } else if spec == "unresolved"
                    || spec.starts_with(['.', '/', '#'])
                    || spec.starts_with("@/")
                    || spec.starts_with("~/")
                    || alias
                    || local_pkg.is_some()
                {
                    Unknown
                } else {
                    External(spec.into(), "*".into())
                };
                resolved.insert((i, spec.into()), t);
            }
        }
        Self {
            modules,
            models,
            resolved,
        }
    }
    fn import(&self, i: usize, s: &str, k: &str, seen: &mut HashSet<(usize, String)>) -> Target {
        match self.resolved.get(&(i, s.into())) {
            Some(Namespace(j)) if k == "<commonjs>" && self.modules[*j].commonjs_default => {
                self.export(*j, "default", seen)
            }
            Some(Namespace(j)) if k == "*" || k == "<commonjs>" => Namespace(*j),
            Some(Namespace(j)) => self.export(*j, k, seen),
            Some(External(p, _)) => {
                External(p.clone(), if k == "<commonjs>" { "*" } else { k }.into())
            }
            _ => Unknown,
        }
    }
    fn export(&self, i: usize, k: &str, seen: &mut HashSet<(usize, String)>) -> Target {
        if !seen.insert((i, k.into())) {
            return Unknown;
        }
        let m = &self.modules[i];
        let result = match m.exports.get(k) {
            Some(Binding::Def(d)) => match m.binding(d, 0) {
                Some(Binding::Import(s, name)) => self.import(i, s, name, seen),
                _ if m.defs.contains_key(d) => Local(i, d.clone(), k.into()),
                _ => Unknown,
            },
            Some(Binding::Import(s, n)) => self.import(i, s, n, seen),
            _ if k == "default" => Unknown,
            _ => {
                let mut hits = m
                    .stars
                    .iter()
                    .map(|s| self.import(i, s, k, seen))
                    .filter(|v| *v != Unknown);
                let first = hits.next().unwrap_or(Unknown);
                if hits.all(|v| v == first) {
                    first
                } else {
                    Unknown
                }
            }
        };
        seen.remove(&(i, k.into()));
        result
    }
    pub fn imported(&self, i: usize, s: &str, k: &str) -> Target {
        self.import(i, s, k, &mut HashSet::new())
    }
    pub fn binding(&self, i: usize, k: &str, at: usize) -> Target {
        match self.modules[i].binding(k, at) {
            Some(Binding::Import(s, n)) => self.imported(i, s, n),
            Some(Binding::Def(d)) => Local(i, d.clone(), d.clone()),
            _ => Unknown,
        }
    }
    pub fn is_bound(&self, i: usize, k: &str, at: usize) -> bool {
        self.modules[i].binding(k, at).is_some()
    }
    pub fn member(&self, t: Target, p: &[&str]) -> Target {
        if p.is_empty() {
            return t;
        }
        match t {
            Namespace(i) => self.member(self.export(i, p[0], &mut HashSet::new()), &p[1..]),
            External(s, k) => External(
                s,
                if k == "*" {
                    p.join(".")
                } else {
                    format!("{k}.{}", p.join("."))
                },
            ),
            Local(i, d, _) => {
                let q = format!("{d}.{}", p.join("."));
                if self.modules[i].defs.contains_key(&q) {
                    Local(i, q.clone(), q)
                } else {
                    Unknown
                }
            }
            Unknown => Unknown,
        }
    }
    pub fn target(&self, i: usize, n: N) -> Target {
        let p = self.modules[i].s.path_parts(n);
        if p.is_empty() {
            return Unknown;
        }
        self.member(self.binding(i, p[0], n.start_byte()), &p[1..])
    }
    pub fn repr(&self, t: Target, import: bool) -> String {
        match t {
            Unknown => "unresolved".into(),
            Namespace(i) => format!("repo:{}", self.modules[i].s.path),
            Local(i, d, k) => format!(
                "repo:{}#{}",
                self.modules[i].s.path,
                if import { k } else { d }
            ),
            External(p, _) if import => format!("ext:{p}"),
            External(p, k) => format!("ext:{p}#{}", if k == "*" { "default" } else { &k }),
        }
    }
}
