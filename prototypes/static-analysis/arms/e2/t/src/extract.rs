use crate::{
    index::{
        Project,
        Target::{self, *},
    },
    syntax::*,
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
const U: &str = "unresolved";
const HTTP: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
type Symbol = (usize, String);
type Mounts = HashMap<Symbol, Vec<(Symbol, String)>>;
pub struct Extract<'a, 't> {
    p: &'a Project<'t>,
    repo: &'a str,
    pub rows: Vec<Value>,
    mounts: Mounts,
    tables: HashMap<Symbol, String>,
    relational: HashMap<String, BTreeSet<String>>,
}
fn symbol(t: Target) -> Option<Symbol> {
    match t {
        Local(i, q, _) => Some((i, q)),
        _ => None,
    }
}
fn next_route(path: &str) -> Option<String> {
    let mut seg = path.split('/').collect::<Vec<_>>();
    if seg.pop()?.split('.').next()? != "route" {
        return None;
    }
    let app = seg.iter().rposition(|p| *p == "app")?;
    Some(format!(
        "/{}",
        seg[app + 1..]
            .iter()
            .filter(|s| !(s.starts_with('(') && s.ends_with(')') || s.starts_with('@')))
            .map(|s| {
                if s.starts_with('[') && s.ends_with(']') {
                    let p = s.trim_matches(['[', ']']);
                    p.strip_prefix("...")
                        .map(|p| format!(":{p}*"))
                        .unwrap_or_else(|| format!(":{p}"))
                } else {
                    s.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    ))
}
fn static_path<'a>(s: &'a Source, n: N) -> &'a str {
    if kids(n).any(|x| x.kind() == "template_substitution") {
        U
    } else {
        s.lit(n).unwrap_or(U)
    }
}
fn joined(a: &str, b: &str) -> String {
    if a == U || b == U {
        return U.into();
    }
    let p = format!("{}/{}", a.trim_end_matches('/'), b.trim_start_matches('/'));
    if p == "/" {
        p
    } else {
        p.trim_end_matches('/').into()
    }
}
fn prefixes(m: &Mounts, k: &Symbol, visited: &mut HashSet<Symbol>) -> BTreeSet<String> {
    if !visited.insert(k.clone()) {
        return BTreeSet::from([U.into()]);
    }
    let mut out = BTreeSet::new();
    if let Some(v) = m.get(k) {
        for (parent, path) in v {
            for base in prefixes(m, parent, visited) {
                out.insert(joined(&base, path));
            }
        }
    } else {
        out.insert(String::new());
    }
    visited.remove(k);
    out
}
fn continuation(n: N) -> impl Iterator<Item = N> {
    std::iter::successors(Some(n), |v| {
        let m = v.parent()?;
        if field(m, "object") == Some(*v) {
            let c = m.parent()?;
            if callee(c) == Some(m) {
                return Some(c);
            }
        }
        None
    })
    .skip(1)
}
fn member_name<'a>(s: &'a Source, n: N) -> Option<&'a str> {
    Some(s.t(field(callee(n)?, "property")?))
}
fn sdk(pkg: &str) -> bool {
    matches!(
        pkg,
        "stripe"
            | "resend"
            | "openai"
            | "nodemailer"
            | "@sendgrid/mail"
            | "twilio"
            | "@anthropic-ai/sdk"
    ) || pkg.starts_with("@aws-sdk/client-")
        || pkg.starts_with("@sentry/")
}
fn unwrap(mut n: N) -> N {
    while matches!(
        n.kind(),
        "await_expression"
            | "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression"
    ) {
        let Some(c) = n.named_child(0) else { break };
        n = c
    }
    n
}
impl<'a, 't> Extract<'a, 't> {
    pub fn new(p: &'a Project<'t>, repo: &'a str) -> Self {
        let mut e = Self {
            p,
            repo,
            rows: vec![],
            mounts: HashMap::new(),
            tables: HashMap::new(),
            relational: HashMap::new(),
        };
        for (i, m) in p.modules.iter().enumerate() {
            for (q, d) in &m.defs {
                if let Some(v) = field(*d, "value")
                    && let Some(c) = callee(v)
                    && let External(pkg, k) = p.target(i, c)
                    && pkg.starts_with("drizzle-orm/")
                    && matches!(
                        k.as_str(),
                        "pgTable" | "mysqlTable" | "sqliteTable" | "singlestoreTable"
                    )
                    && let Some(table) = arg(v, 0).and_then(|x| m.s.lit(x))
                {
                    e.tables.insert((i, q.clone()), table.into());
                    e.relational
                        .entry(q.clone())
                        .or_default()
                        .insert(table.into());
                }
            }
        }
        for (i, m) in p.modules.iter().enumerate() {
            for &n in &m.sites {
                if member_name(m.s, n) != Some("use") {
                    continue;
                }
                let receiver = field(callee(n).unwrap(), "object").unwrap();
                let Some(parent) = symbol(p.target(i, receiver)) else {
                    continue;
                };
                if !e.express(i, receiver) {
                    continue;
                }
                let Some(first) = arg(n, 0) else { continue };
                let omitted = e.express(i, first);
                let paths = if omitted {
                    vec![""]
                } else if first.kind() == "array" {
                    kids(first).map(|x| static_path(m.s, x)).collect()
                } else {
                    vec![static_path(m.s, first)]
                };
                for router in field(n, "arguments")
                    .into_iter()
                    .flat_map(kids)
                    .skip(if omitted { 0 } else { 1 })
                {
                    if let Some(child) = symbol(p.target(i, router))
                        && e.express(i, router)
                    {
                        for prefix in &paths {
                            e.mounts
                                .entry(child.clone())
                                .or_default()
                                .push((parent.clone(), (*prefix).into()));
                        }
                    }
                }
            }
        }
        e
    }
    fn push(&mut self, i: usize, cls: &str, n: N, key: Value, attrs: Value) {
        self.rows.push(json!({"repo":self.repo,"class":cls,"unit":self.p.modules[i].s.span(n),"key":key,"attrs":attrs}));
    }
    // Follow simple aliases and initializers. Returned classes require a unique syntactic
    // return of a constructor; conditional/ambiguous values stay unresolved.
    fn origin(&self, i: usize, n: N, depth: u8) -> Target {
        if depth == 0 {
            return Unknown;
        }
        let n = unwrap(n);
        let target = self.p.target(i, n);
        let s = self.p.modules[i].s;
        if let ["this", key] = s.path_parts(n).as_slice()
            && let Some(class) = parents(n).find(|a| a.kind() == "class_declaration")
            && let Some(k) = name(class)
        {
            let field_name = format!("{}.{}", s.qualified(class, s.t(k)), key);
            if let Some(val) = self.p.modules[i]
                .defs
                .get(&field_name)
                .and_then(|d| field(*d, "value"))
            {
                return self.origin(i, val, depth - 1);
            }
        }
        if let Local(j, ref q, _) = target
            && let Some(&d) = self.p.modules[j].defs.get(q)
            && let Some(v) = field(d, "value")
        {
            return self.origin(j, v, depth - 1);
        }
        if let Some(c) = callee(n) {
            let t = self.p.target(i, c);
            if matches!(&t,External(p,k) if p=="react"&&k=="useMemo")
                && let Some(b) = arg(n, 0).and_then(|x| field(x, "body"))
            {
                return self.origin(i, b, depth - 1);
            }
            if n.kind() == "new_expression" || matches!(t, External(..)) {
                return t;
            }
            if let Local(j, ref q, _) = t
                && let Some(d) = self.p.modules[j].defs.get(q)
            {
                let f = field(*d, "value").unwrap_or(*d);
                if let Some(body) = field(f, "body") {
                    let mut pending = vec![body];
                    let mut returns = vec![];
                    while let Some(x) = pending.pop() {
                        if x.kind() == "return_statement" {
                            returns.push(x.named_child(0));
                        } else if !function(x) {
                            pending.extend(kids(x));
                        }
                    }
                    if body.kind() != "statement_block" {
                        returns.push(Some(body))
                    }
                    if !returns.is_empty() {
                        let mut constructors = returns.into_iter().map(|v| {
                            v.map(unwrap)
                                .filter(|x| x.kind() == "new_expression")
                                .map(|v| self.origin(j, v, depth - 1))
                                .unwrap_or(Unknown)
                        });
                        let one = constructors.next().unwrap();
                        if constructors.all(|x| x == one) {
                            return one;
                        }
                    }
                }
            }
        }
        target
    }
    fn express(&self, i: usize, n: N) -> bool {
        matches!(self.origin(i,n,5),External(p,k) if p=="express"&&matches!(k.as_str(),"default"|"*"|"Router"|"default.Router"))
    }
    fn table(&self, i: usize, n: N, depth: u8) -> Option<String> {
        let key = symbol(self.p.target(i, n))?;
        if let Some(t) = self.tables.get(&key) {
            return Some(t.clone());
        }
        if depth == 0 {
            return None;
        }
        let (j, q) = key;
        let d = *self.p.modules[j].defs.get(&q)?;
        let v = field(d, "value")?;
        if let Some(c) = callee(v)
            && matches!(self.p.target(j,c),External(p,k) if p.starts_with("drizzle-orm") && k=="alias")
        {
            self.table(j, arg(v, 0)?, depth - 1)
        } else {
            self.table(j, v, depth - 1)
        }
    }
    fn routes_actions(&mut self, i: usize) {
        let m = &self.p.modules[i];
        let route = next_route(&m.s.path);
        let server = m.s.directive(m.s.tree.root_node(), "use server");
        for (unit, key, q) in &m.exported {
            if let Some(path) = &route
                && HTTP.contains(&key.as_str())
            {
                self.push(
                    i,
                    "route_handler",
                    *unit,
                    json!({"framework":"next_app","method":key,"path":path}),
                    json!({}),
                );
            }
            let Some(d) = m.defs.get(q) else { continue };
            let v = field(*d, "value").unwrap_or(*d);
            let chain = m.s.chain(v);
            let wrapped = chain
                .iter()
                .any(|(k, _)| matches!(k.as_str(), "action" | "stateAction"));
            let inline = field(v, "body").is_some_and(|b| m.s.directive(b, "use server"));
            if (server && (function(v) || callee(v).is_some()))
                || inline
                || wrapped && self.action_wrapper(i, v, 5)
            {
                let wrappers = chain
                    .iter()
                    .map(|(k, n)| {
                        let parts = callee(*n).map(|c| m.s.path_parts(c)).unwrap_or_default();
                        if parts.is_empty() {
                            k.clone()
                        } else {
                            parts.join(".")
                        }
                    })
                    .collect::<Vec<_>>();
                self.push(
                    i,
                    "server_action",
                    *unit,
                    json!({"name":key}),
                    json!({"wrapper_chain":wrappers}),
                );
            }
        }
    }
    fn action_wrapper(&self, i: usize, n: N, depth: u8) -> bool {
        if depth == 0 {
            return false;
        }
        let mut root = unwrap(n);
        while let Some(c) = callee(root) {
            let parts = self.p.modules[i].s.path_parts(c);
            if let Some(k) = parts.first() {
                let t = self.p.binding(i, k, c.start_byte());
                return match t {
                    External(p, _) => p == "next-safe-action",
                    Local(j, q, _) => self.p.modules[j]
                        .defs
                        .get(&q)
                        .and_then(|d| field(*d, "value"))
                        .is_some_and(|v| self.action_wrapper(j, v, depth - 1)),
                    _ => false,
                };
            }
            let Some(obj) = field(c, "object") else { break };
            root = obj;
        }
        false
    }
    fn prisma_client(&self, i: usize, n: N, depth: u8) -> bool {
        if depth == 0 {
            return false;
        }
        if matches!(self.origin(i,n,3),External(p,k) if (p=="@prisma/client"||p.ends_with("/client")) &&k=="PrismaClient")
        {
            return true;
        }
        let n = unwrap(n);
        if n.kind() == "binary_expression"
            && field(n, "operator").is_some_and(|op| matches!(op.kind(), "??" | "||"))
        {
            return field(n, "right").is_some_and(|r| self.prisma_client(i, r, depth - 1));
        }
        if let Some((j, q)) = symbol(self.p.target(i, n))
            && let Some(v) = self.p.modules[j]
                .defs
                .get(&q)
                .and_then(|d| field(*d, "value"))
        {
            return self.prisma_client(j, v, depth - 1);
        }
        // The interactive transaction callback receives another Prisma client.
        if n.kind() == "identifier" {
            for f in parents(n).filter(|v| function(*v)) {
                if let Some(params) = field(f, "parameters")
                    && kids(params)
                        .next()
                        .and_then(|v| field(v, "pattern").or_else(|| name(v)))
                        .is_some_and(|p| self.p.modules[i].s.t(p) == self.p.modules[i].s.t(n))
                    && let Some(call) = f.parent().and_then(|a| a.parent())
                    && member_name(self.p.modules[i].s, call) == Some("$transaction")
                    && let Some(r) = callee(call).and_then(|c| field(c, "object"))
                {
                    return self.prisma_client(i, r, depth - 1);
                }
            }
        }
        false
    }
    fn orm(&mut self, i: usize, n: N, c: N, parts: &[&str]) {
        let m = &self.p.modules[i];
        let Some(&op) = parts.last() else { return };
        if parts.len() < 2 {
            return;
        }
        let chain: Vec<_> = continuation(n).collect();
        let relational = parts.len() >= 4
            && parts[parts.len() - 3] == "query"
            && matches!(op, "findMany" | "findFirst");
        let table_node = match op {
            "select" | "selectDistinct" => chain
                .iter()
                .find(|x| member_name(m.s, **x) == Some("from"))
                .and_then(|x| arg(*x, 0)),
            "update" | "insert" | "delete" => arg(n, 0),
            _ => None,
        };
        let table = table_node.and_then(|x| self.table(i, x, 4));
        let direct=field(c,"object").is_some_and(|r|matches!(self.origin(i,r,5),External(p,k) if p.starts_with("drizzle-orm/")&&k=="drizzle"));
        let sql = arg(n, 0).filter(|x| {
            callee(*x).is_some_and(
                |f| matches!(self.p.target(i,f),External(p,k) if p=="drizzle-orm"&&k=="sql"),
            )
        });
        if table.is_some()
            || direct
            || relational && !self.tables.is_empty()
            || op == "execute" && sql.is_some()
        {
            let mut table = table;
            let operation = match op {
                "insert"
                    if chain.iter().any(|x| {
                        matches!(
                            member_name(m.s, *x),
                            Some("onConflictDoUpdate" | "onDuplicateKeyUpdate")
                        )
                    }) =>
                {
                    "upsert"
                }
                "insert" => "create",
                "select" | "selectDistinct" => "read",
                "update" => "update",
                "delete" => "delete",
                "findMany" | "findFirst" if relational => {
                    table = self
                        .relational
                        .get(parts[parts.len() - 2])
                        .filter(|s| s.len() == 1)
                        .and_then(|s| s.first().cloned());
                    "read"
                }
                "execute" => {
                    if let Some(template) = sql.and_then(|v| field(v, "arguments")) {
                        let text = m.s.t(template).trim_matches('`');
                        let tokens = text.split_whitespace().collect::<Vec<_>>();
                        let names = tokens
                            .windows(2)
                            .filter(|w| {
                                matches!(
                                    w[0].to_ascii_uppercase().as_str(),
                                    "INTO" | "FROM" | "UPDATE" | "JOIN"
                                )
                            })
                            .map(|w| w[1].trim_matches('"'))
                            .collect::<BTreeSet<_>>();
                        if names.len() == 1
                            && self
                                .tables
                                .values()
                                .any(|x| Some(&x.as_str()) == names.first())
                        {
                            table = names.first().map(|v| v.to_string())
                        }
                    }
                    "raw"
                }
                _ => return,
            };
            self.push(
                i,
                "orm_site",
                c,
                json!({"orm":"drizzle","model":table.as_deref().unwrap_or(U),"op":operation}),
                json!({}),
            );
            return;
        }
        let model = parts
            .get(parts.len().saturating_sub(2))
            .and_then(|k| self.p.models.get(*k));
        let receiver = field(c, "object").and_then(|r| {
            if op.starts_with('$') {
                Some(r)
            } else {
                field(r, "object")
            }
        });
        let prisma = receiver.is_some_and(|r| self.prisma_client(i, r, 5));
        if !prisma {
            return;
        }
        let operation = match op {
            "findUnique" | "findFirst" | "findMany" | "findUniqueOrThrow" | "findFirstOrThrow"
            | "count" | "aggregate" | "groupBy" => "read",
            "create" | "createMany" | "createManyAndReturn" => "create",
            "update" | "updateMany" | "updateManyAndReturn" => "update",
            "delete" | "deleteMany" => "delete",
            "upsert" => "upsert",
            "$queryRaw" | "$queryRawUnsafe" | "$executeRaw" | "$executeRawUnsafe" => "raw",
            _ => return,
        };
        self.push(
            i,
            "orm_site",
            c,
            json!({"orm":"prisma","model":model.map(String::as_str).unwrap_or(U),"op":operation}),
            json!({}),
        );
    }
    fn edge(&mut self, i: usize, n: N, c: N, p: &[&str]) {
        if p.is_empty() || field(n, "arguments").is_some_and(|a| a.kind() == "template_string") {
            return;
        }
        let root = self.p.binding(i, p[0], c.start_byte());
        let mut target = self.p.member(root.clone(), &p[1..]);
        if let Local(j, q, _) = &target
            && self.p.modules[*j].defs.get(q).is_some_and(|d| {
                matches!(
                    d.kind(),
                    "identifier" | "shorthand_property_identifier_pattern"
                )
            })
        {
            // A destructured binding identifies a variable, not the body of the callback it holds.
            target = Unknown;
        }
        if target == Unknown
            && let Some(obj) = field(c, "object")
        {
            let mut base = obj;
            while let Some(x) = field(base, "object") {
                base = x
            }
            if let Local(j, q, k) = self.origin(i, base, 4) {
                target = self.p.member(Local(j, q, k), &p[1..]);
            }
        }
        if target == Unknown
            && (!self.p.is_bound(i, p[0], c.start_byte()) || matches!(root, External(..)))
        {
            return;
        }
        if target == Unknown
            && p.len() > 1
            && matches!(
                p.last(),
                Some(
                    &"map"
                        | &"filter"
                        | &"reduce"
                        | &"push"
                        | &"join"
                        | &"split"
                        | &"includes"
                        | &"then"
                        | &"catch"
                        | &"forEach"
                        | &"slice"
                        | &"toString"
                )
            )
        {
            return;
        }
        // External instances have no import-bound member edge.
        if target == Unknown
            && let Some(obj) = field(c, "object")
            && matches!(self.origin(i, obj, 4), External(..))
        {
            return;
        }
        if n.kind() == "call_expression" && matches!(p, ["import"] | ["require"]) {
            return;
        }
        let scope = match &target {
            External(..) => "external",
            Local(j, _, _) if *j == i => "same_file",
            Local(..) => "cross_file",
            _ => U,
        };
        self.push(
            i,
            "call_edge",
            c,
            json!({"target":self.p.repr(target,false)}),
            json!({"edge_scope":scope}),
        );
    }
    fn env(&mut self, i: usize, n: N) {
        let s = self.p.modules[i].s;
        let Some(obj) = field(n, "object") else {
            return;
        };
        let direct = s.path_parts(obj) == ["process", "env"]
            && !self.p.is_bound(i, "process", n.start_byte());
        let wrapper = matches!(self.origin(i,obj,5),External(p,k) if p.starts_with("@t3-oss/env-")&&k=="createEnv");
        if !(direct || wrapper) {
            return;
        }
        let key = field(n, "property")
            .map(|k| s.t(k))
            .or_else(|| field(n, "index").and_then(|k| s.lit(k)))
            .unwrap_or(U);
        self.push(i, "env_key", n, json!({"name":key}), json!({}));
    }
    fn outbound(&mut self, i: usize, n: N, c: N, parts: &[&str]) {
        let m = &self.p.modules[i];
        let pkg_key = self.p.target(i, c);
        let first = arg(n, 0);
        let opts = arg(n, 1);
        let mut method = None;
        let mut url = None;
        let mut external = false;
        let key = if parts == ["fetch"] && !self.p.is_bound(i, "fetch", n.start_byte())
            || parts == ["globalThis", "fetch"]
            || parts == ["window", "fetch"]
        {
            url = first.and_then(|a| m.s.lit(a));
            method = Some(
                opts.and_then(|o| m.s.prop(o, "method"))
                    .map(|v| m.s.lit(v).unwrap_or(U))
                    .unwrap_or("GET")
                    .to_uppercase(),
            );
            json!({"client":"fetch","package":"","operation":""})
        } else {
            let receiver = field(c, "object");
            let origin = receiver.map(|v| self.origin(i, v, 5)).unwrap_or(Unknown);
            let root = parts
                .first()
                .map(|k| self.p.binding(i, k, n.start_byte()))
                .unwrap_or(Unknown);
            let mut count = 1;
            let base = if let Some(mut obj) = receiver {
                let mut found = Unknown;
                loop {
                    let t = self.origin(i, obj, 5);
                    if matches!(t, External(..)) {
                        count = m.s.path_parts(obj).len();
                        found = t;
                        break;
                    }
                    let Some(inner) = field(obj, "object") else {
                        break;
                    };
                    obj = inner;
                }
                found
            } else {
                Unknown
            };
            let op = parts.get(count..).unwrap_or(&[]).join(".");
            if matches!(&root,External(p,_) if p=="axios")
                || matches!(&origin,External(p,_) if p=="axios")
            {
                let operation = parts.last().copied().unwrap_or("");
                let operation = if parts.len() == 1 { "" } else { operation };
                if operation == "create" {
                    return;
                }
                let config = first.filter(|x| x.kind() == "object");
                url = config
                    .and_then(|o| m.s.prop(o, "url"))
                    .or(first)
                    .and_then(|a| m.s.lit(a));
                method = if operation.is_empty() || operation == "request" {
                    Some(
                        config
                            .and_then(|o| m.s.prop(o, "method"))
                            .and_then(|x| m.s.lit(x))
                            .unwrap_or("GET")
                            .to_uppercase(),
                    )
                } else if HTTP.contains(&operation.to_uppercase().as_str()) {
                    Some(operation.to_uppercase())
                } else {
                    return;
                };
                json!({"client":"axios","package":"axios","operation":operation})
            } else if let External(pkg, k) = &pkg_key
                && sdk(pkg)
                && (n.kind() == "new_expression" && !k.ends_with("Command")
                    || pkg.starts_with("@sentry/") && k.starts_with("capture"))
            {
                external = true;
                json!({"client":"sdk","package":pkg,"operation":if n.kind()=="new_expression"{"new"}else{k}})
            } else if let External(pkg, _) = &base
                && sdk(pkg)
                && !op.is_empty()
                && !matches!(root, External(..))
            {
                external = true;
                if pkg.starts_with("@aws-sdk/client-") && op == "send" {
                    method = first
                        .and_then(callee)
                        .and_then(|f| match self.p.target(i, f) {
                            External(_, k) => ["Head", "Get", "Put", "Delete", "Post"]
                                .into_iter()
                                .find(|prefix| k.starts_with(prefix))
                                .map(str::to_uppercase),
                            _ => None,
                        });
                }
                json!({"client":"sdk","package":pkg,"operation":op})
            } else if let External(pkg, k) = base
                && pkg.starts_with("@trpc/")
                && matches!(
                    k.as_str(),
                    "createTRPCReact"
                        | "createTRPCNext"
                        | "createTRPCProxyClient"
                        | "createTRPCClient"
                        | "createTRPCOptionsProxy"
                )
                && matches!(
                    parts.last(),
                    Some(
                        &"useMutation"
                            | &"useQuery"
                            | &"useInfiniteQuery"
                            | &"query"
                            | &"mutate"
                            | &"subscribe"
                    )
                )
            {
                self.push(
                    i,
                    "outbound_call",
                    receiver.unwrap_or(c),
                    json!({"client":"fetch","package":"@trpc/client","operation":"trpc"}),
                    json!({"target_route":U}),
                );
                return;
            } else {
                return;
            }
        };
        let dest = if external
            || url.is_some_and(|u| u.starts_with("https://") || u.starts_with("http://"))
        {
            "external"
        } else {
            U
        };
        let mut attrs = json!({"target_route":dest});
        if let Some(u) = url {
            attrs["url_template"] = json!(u)
        }
        if let Some(v) = method {
            attrs["method"] = json!(v)
        }
        self.push(i, "outbound_call", c, key, attrs);
    }
    fn rtk_base(&self, i: usize, n: N, depth: u8) -> Option<String> {
        if depth == 0 {
            return None;
        }
        let c = callee(n)?;
        match self.p.target(i, c) {
            External(p, k) if p.starts_with("@reduxjs/toolkit/") && k == "createApi" => {
                let base = self.p.modules[i].s.prop(arg(n, 0)?, "baseQuery")?;
                let f = callee(base)?;
                if !matches!(self.p.target(i,f),External(p,k) if p.starts_with("@reduxjs/toolkit/")&&k=="fetchBaseQuery")
                {
                    return None;
                }
                Some(
                    arg(base, 0)
                        .and_then(|a| self.p.modules[i].s.prop(a, "baseUrl"))
                        .map(|v| self.p.modules[i].s.lit(v).unwrap_or(U))
                        .unwrap_or("")
                        .into(),
                )
            }
            _ if member_name(self.p.modules[i].s, n) == Some("injectEndpoints") => {
                let (j, q) = symbol(self.p.target(i, field(c, "object")?))?;
                self.rtk_base(
                    j,
                    field(*self.p.modules[j].defs.get(&q)?, "value")?,
                    depth - 1,
                )
            }
            _ => None,
        }
    }
    fn declarative(&mut self, i: usize, n: N) {
        let s = self.p.modules[i].s;
        let Some(v) = field(n, "value") else { return };
        let Some(k) = name(n) else { return };
        if s.t(k).trim_matches(['\'', '"']) != "url" {
            return;
        }
        // Only the returned request descriptor owns this URL. A request body
        // or another nested object can itself have a field named url.
        let Some(obj) = n.parent() else { return };
        let Some(owner) = parents(obj).find(|v| {
            !matches!(
                v.kind(),
                "as_expression" | "parenthesized_expression" | "satisfies_expression"
            )
        }) else {
            return;
        };
        let fun = if owner.kind() == "return_statement" {
            parents(owner).find(|f| function(*f))
        } else {
            Some(owner).filter(|f| function(*f))
        };
        let Some(query) = fun
            .and_then(|f| {
                if f.kind() == "method_definition" {
                    Some(f)
                } else {
                    f.parent()
                }
            })
            .filter(|p| name(*p).is_some_and(|key| s.t(key).trim_matches(['\'', '"']) == "query"))
        else {
            return;
        };
        let Some(endpoint) = parents(query).find(|x| x.kind() == "call_expression") else {
            return;
        };
        if !matches!(
            member_name(s, endpoint),
            Some("query" | "mutation" | "infiniteQuery")
        ) {
            return;
        }
        let Some(base) = parents(endpoint)
            .filter(|x| x.kind() == "call_expression")
            .find_map(|x| self.rtk_base(i, x, 5))
        else {
            return;
        };
        let method = n
            .parent()
            .and_then(|o| s.prop(o, "method"))
            .map(|v| s.lit(v).unwrap_or(U))
            .unwrap_or("GET")
            .to_uppercase();
        let url = s
            .lit(v)
            .map(|u| {
                if u.starts_with("http") || base.is_empty() {
                    u.into()
                } else {
                    joined(&base, u)
                }
            })
            .unwrap_or_else(|| U.into());
        let dest = if url.starts_with("http://") || url.starts_with("https://") {
            "external"
        } else {
            U
        };
        self.push(
            i,
            "outbound_call",
            v,
            json!({"client":"fetch","package":"@reduxjs/toolkit","operation":"rtk-query"}),
            json!({"method":method,"url_template":url,"target_route":dest}),
        );
    }
    pub fn run(mut self) -> Vec<Value> {
        for (i, m) in self.p.modules.iter().enumerate() {
            self.routes_actions(i);
            for (unit, s, k) in &m.imports {
                self.push(
                    i,
                    "import_resolution",
                    *unit,
                    json!({"target":self.p.repr(self.p.imported(i,s,k),true)}),
                    json!({}),
                );
            }
            for &n in &m.sites {
                match n.kind() {
                    "member_expression" | "subscript_expression" => self.env(i, n),
                    "pair" => self.declarative(i, n),
                    "call_expression" | "new_expression" => {
                        let Some(c) = callee(n) else { continue };
                        let parts = m.s.path_parts(c);
                        self.edge(i, n, c, &parts);
                        self.orm(i, n, c, &parts);
                        self.outbound(i, n, c, &parts);
                        if let Some(op) = member_name(m.s, n) {
                            let method = op.to_uppercase();
                            if HTTP.contains(&method.as_str()) || op == "all" {
                                let obj = field(c, "object").unwrap();
                                let chained = member_name(m.s, obj) == Some("route");
                                let receiver = if chained {
                                    callee(obj).and_then(|x| field(x, "object")).unwrap_or(obj)
                                } else {
                                    obj
                                };
                                if self.express(i, receiver)
                                    && let Some(k) = symbol(self.p.target(i, receiver))
                                    && (chained || arg(n, 1).is_some())
                                {
                                    let path = arg(if chained { obj } else { n }, 0)
                                        .map(|v| static_path(m.s, v))
                                        .unwrap_or(U);
                                    for base in prefixes(&self.mounts, &k, &mut HashSet::new()) {
                                        self.push(i,"route_handler",c,json!({"framework":"express","method":method,"path":joined(&base,path)}),json!({}));
                                    }
                                }
                            }
                        }
                    }
                    _ => (),
                }
            }
        }
        self.link_routes();
        self.rows
    }
    fn link_routes(&mut self) {
        let routes: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r["class"] == "route_handler")
            .map(|r| (r["key"].clone(), r["unit"].clone()))
            .collect();
        for r in &mut self.rows {
            if r["class"] != "outbound_call" || r["attrs"]["target_route"] != U {
                continue;
            }
            let a = &r["attrs"];
            let Some(url) = a["url_template"]
                .as_str()
                .filter(|s| s.starts_with('/') && !s.starts_with("//"))
            else {
                continue;
            };
            let url = url
                .split(['?', '#'])
                .next()
                .unwrap_or(url)
                .trim_matches('/')
                .split('/')
                .collect::<Vec<_>>();
            let mut matches = routes.iter().filter(|(k, _)| {
                if k["method"] != a["method"] {
                    return false;
                }
                let p = k["path"]
                    .as_str()
                    .unwrap_or("")
                    .trim_matches('/')
                    .split('/')
                    .collect::<Vec<_>>();
                p.len() == url.len()
                    && p.iter()
                        .zip(&url)
                        .all(|(x, y)| x.starts_with(':') || x == y)
            });
            if let Some((_, unit)) = matches.next()
                && matches.next().is_none()
            {
                r["attrs"]["target_route"] = unit.clone()
            }
        }
    }
}
