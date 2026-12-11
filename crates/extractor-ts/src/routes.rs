use crate::{
    Sink,
    ast::*,
    attr_map,
    graph::{Graph, Origin, U},
    index::is_fn,
};
use appintel_model::{FactKey, Framework};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
pub struct Route<'a> {
    pub f: usize,
    pub unit: &'a N,
    pub function: Option<(usize, &'a N)>,
    pub framework: Framework,
    pub method: String,
    pub path: String,
    /// An Express route's router and order among that router's registrations.
    pub registration: Option<serde_json::Value>,
}
/// An Express `use` call that registers something other than a router mount.
pub struct UseCall<'a> {
    pub f: usize,
    pub call: &'a N,
    pub matchers: Vec<String>,
    pub registration: serde_json::Value,
}
pub struct Found<'a> {
    pub routes: Vec<Route<'a>>,
    pub uses: Vec<UseCall<'a>>,
}
type Router = (usize, usize);
/// `repo:<path>#<binding>`: the file and name of the variable the router was
/// created into, else `unresolved`.
fn router_name(g: &Graph, (file, site): Router) -> String {
    let ix = &g.files[file];
    let binding = ix
        .defs
        .values()
        .find(|d| std::ptr::eq(unwrap(d.value), site as *const N));
    format!(
        "repo:{}#{}",
        ix.file.path,
        binding.map_or(U, |d| d.q.as_str())
    )
}
fn router(o: Origin) -> Option<(Router, bool)> {
    match o {
        Origin::Product {
            pkg,
            factory,
            member,
            file,
            site,
        } if pkg == "express" && member.is_empty() => match factory.as_str() {
            "" | "default" => Some(((file, site), true)),
            "Router" | "default.Router" => Some(((file, site), false)),
            _ => None,
        },
        _ => None,
    }
}
fn paths(n: &N) -> Vec<String> {
    match kind(n) {
        "Literal" => vec![n["value"].as_str().unwrap_or(U).into()],
        "ArrayExpression" => items(&n["elements"]).iter().flat_map(paths).collect(),
        _ => vec![U.into()],
    }
}
fn join(p: &str, q: &str) -> String {
    if p == U || q == U {
        return U.into();
    }
    let s = format!("{}/{}", p.trim_end_matches('/'), q.trim_matches('/'));
    if s == "/" {
        s
    } else {
        s.trim_end_matches('/').to_owned()
    }
}
type Mounts = HashMap<Router, Vec<(Router, bool, String)>>;
fn prefixes(r: Router, app: bool, seen: &mut Vec<Router>, mounts: &Mounts) -> BTreeSet<String> {
    if seen.contains(&r) || seen.len() > 24 {
        return BTreeSet::from([U.into()]);
    }
    let mut result = BTreeSet::new();
    if let Some(ms) = mounts.get(&r) {
        seen.push(r);
        for (parent, app, p) in ms {
            for prefix in prefixes(*parent, *app, seen, mounts) {
                result.insert(join(&prefix, p));
            }
        }
        seen.pop();
    } else {
        result.insert(if app { "/" } else { U }.into());
    }
    result
}
fn next_path(path: &str) -> Option<String> {
    let parts = path.split('/').collect::<Vec<_>>();
    let idx = parts.iter().position(|p| *p == "app")?;
    let filename = parts.last()?;
    if filename.split('.').next()? != "route" || idx + 1 >= parts.len() {
        return None;
    }
    let parts = parts[idx + 1..parts.len() - 1]
        .iter()
        .filter(|p| !p.starts_with('(') && !p.starts_with('@'))
        .map(|p| {
            if let Some(s) = p.strip_prefix("[[...").and_then(|p| p.strip_suffix("]]")) {
                format!(":{s}*")
            } else if let Some(s) = p.strip_prefix("[...").and_then(|p| p.strip_suffix(']')) {
                format!(":{s}*")
            } else if let Some(s) = p.strip_prefix('[').and_then(|p| p.strip_suffix(']')) {
                format!(":{s}")
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>();
    Some(format!("/{}", parts.join("/")))
}
fn http(s: &str) -> bool {
    matches!(
        s,
        "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS"
    )
}
fn handler_function<'a>(g: &Graph<'a>, f: usize, handler: &'a N) -> Option<(usize, &'a N)> {
    let handler = unwrap(handler);
    if is_fn(handler) {
        return Some((f, handler));
    }
    if kind(handler) == "ArrayExpression" {
        return handler_function(g, f, items(&handler["elements"]).last()?);
    }
    if let Origin::Def(i, b) = g.value(f, handler) {
        let value = unwrap(g.files[i].defs[&b].value);
        return is_fn(value).then_some((i, value));
    }
    None
}

pub fn routes<'a>(g: &Graph<'a>) -> Found<'a> {
    let mut routes = vec![];
    let mut uses = vec![];
    let mut orders: HashMap<Router, u64> = HashMap::new();
    let mut sites = vec![];
    let mut mounts = Mounts::new();
    for (f, ix) in g.files.iter().enumerate() {
        if let Some(path) = next_path(&ix.file.path) {
            for e in &ix.sites {
                if http(e.name) {
                    routes.push(Route {
                        f,
                        unit: e.unit,
                        function: g.export_def(f, e.name).and_then(|(i, b)| {
                            let value = g.files[i].defs[&b].value;
                            let mut callbacks = Vec::new();
                            inline_functions(value, &mut callbacks);
                            match callbacks.as_slice() {
                                [node] => Some((i, *node)),
                                [] => handler_function(g, i, value),
                                _ => None,
                            }
                        }),
                        framework: Framework::NextApp,
                        method: e.name.into(),
                        path: path.clone(),
                        registration: None,
                    })
                }
            }
        }
        for &call in &ix.calls {
            let c = &call["callee"];
            if kind(c) != "MemberExpression" {
                continue;
            }
            let mut obj = &c["object"];
            let mut path = &call["arguments"][0];
            let method = prop(c);
            if kind(obj) == "CallExpression" && prop(&obj["callee"]) == "route" {
                path = &obj["arguments"][0];
                obj = &obj["callee"]["object"];
            }
            let Some((r, app)) = router(g.value(f, obj)) else {
                continue;
            };
            let registers = method == "use"
                || ((http(&method.to_uppercase()) || method == "all")
                    && (items(&call["arguments"]).len() >= 2
                        || !std::ptr::eq(path, &call["arguments"][0])));
            let registration = registers.then(|| {
                let order = orders.entry(r).or_default();
                *order += 1;
                json!({"router": router_name(g, r), "order": *order - 1})
            });
            if method == "use" {
                let args = items(&call["arguments"]);
                let first = args.first().map(unwrap);
                let matchers = match first {
                    Some(n) if matches!(kind(n), "Literal" | "ArrayExpression") => paths(n),
                    // A path argument that is not a literal: which routes the
                    // use covers is unknown, unlike `use(fn)`, which covers all.
                    Some(n)
                        if args.len() >= 2
                            && matches!(
                                kind(n),
                                "Identifier"
                                    | "MemberExpression"
                                    | "TemplateLiteral"
                                    | "BinaryExpression"
                                    | "ConditionalExpression"
                            )
                            && router(g.value(f, n)).is_none() =>
                    {
                        vec![U.into()]
                    }
                    _ => vec![],
                };
                if args
                    .iter()
                    .skip(usize::from(!matchers.is_empty()))
                    .any(|arg| router(g.value(f, arg)).is_none())
                {
                    uses.push(UseCall {
                        f,
                        call,
                        matchers,
                        registration: registration.clone().expect("a use call registers"),
                    });
                }
                for (i, arg) in items(&call["arguments"]).iter().enumerate() {
                    if let Some((child, _)) = router(g.value(f, arg)) {
                        for p in if i == 0 {
                            vec!["/".into()]
                        } else {
                            paths(path)
                        } {
                            mounts.entry(child).or_default().push((r, app, p));
                        }
                    }
                }
            } else if (http(&method.to_uppercase()) || method == "all")
                && (items(&call["arguments"]).len() >= 2
                    || !std::ptr::eq(path, &call["arguments"][0]))
            {
                let handler = items(&call["arguments"])
                    .last()
                    .and_then(|arg| handler_function(g, f, arg));
                sites.push((
                    f,
                    c,
                    method.to_uppercase(),
                    r,
                    app,
                    paths(path),
                    handler,
                    registration,
                ));
            }
        }
    }
    for (f, unit, method, r, app, paths, function, registration) in sites {
        for prefix in prefixes(r, app, &mut vec![], &mounts) {
            for p in &paths {
                routes.push(Route {
                    f,
                    unit,
                    function,
                    framework: Framework::Express,
                    method: method.clone(),
                    path: join(&prefix, p),
                    registration: registration.clone(),
                })
            }
        }
    }
    Found { routes, uses }
}
fn wrappers(mut v: &N, file: &File) -> Vec<String> {
    let mut chain = vec![];
    while kind(unwrap(v)) == "CallExpression" {
        v = unwrap(v);
        let c = unwrap(&v["callee"]);
        if kind(c) == "MemberExpression" && kind(unwrap(&c["object"])) == "CallExpression" {
            chain.push(prop(c).into());
            v = &c["object"];
        } else {
            chain.push(file.text[start(c)..end(c)].to_owned());
            let Some(inner) = items(&v["arguments"])
                .iter()
                .find(|a| kind(unwrap(a)) == "CallExpression")
            else {
                break;
            };
            v = inner;
        }
    }
    chain
}
/// Find the inline callbacks passed to a wrapper or its nested calls.
fn inline_functions<'a>(n: &'a N, out: &mut Vec<&'a N>) {
    let n = unwrap(n);
    if is_fn(n) {
        out.push(n);
    } else if kind(n) == "CallExpression" {
        for arg in items(&n["arguments"]) {
            inline_functions(arg, out);
        }
    }
}
pub fn actions(g: &Graph, f: usize, out: &mut Sink) {
    let ix = &g.files[f];
    let file_directive = directive(&ix.file.tree, "use server");
    for e in &ix.sites {
        let Some((i, b)) = g.export_def(f, e.name) else {
            continue;
        };
        let d = &g.files[i].defs[&b];
        let v = unwrap(d.value);
        let mut callbacks = Vec::new();
        inline_functions(v, &mut callbacks);
        let mut directed = callbacks
            .iter()
            .copied()
            .filter(|node| directive(&node["body"], "use server"));
        let inline = directed.next();
        if (file_directive && (is_fn(v) || kind(v) == "CallExpression")) || inline.is_some() {
            let implementation = match (inline, callbacks.as_slice()) {
                (Some(node), _) if directed.next().is_none() => Some(node),
                (None, [node]) => Some(*node),
                _ => None,
            };
            out.fact_in(
                ix,
                e.unit,
                FactKey::ServerAction {
                    name: e.name.into(),
                },
                attr_map([("wrapper_chain", json!(wrappers(v, g.files[i].file)))]),
                implementation.and_then(|node| g.files[i].function_at(node)),
            )
        }
    }
}
