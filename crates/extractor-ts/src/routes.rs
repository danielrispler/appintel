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
    pub framework: Framework,
    pub method: String,
    pub path: String,
}
type Router = (usize, usize);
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
pub fn routes<'a>(g: &Graph<'a>) -> Vec<Route<'a>> {
    let mut routes = vec![];
    let mut sites = vec![];
    let mut mounts = Mounts::new();
    for (f, ix) in g.files.iter().enumerate() {
        if let Some(path) = next_path(&ix.file.path) {
            for e in &ix.sites {
                if http(e.name) {
                    routes.push(Route {
                        f,
                        unit: e.unit,
                        framework: Framework::NextApp,
                        method: e.name.into(),
                        path: path.clone(),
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
            if method == "use" {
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
                sites.push((f, c, method.to_uppercase(), r, app, paths(path)));
            }
        }
    }
    for (f, unit, method, r, app, paths) in sites {
        for prefix in prefixes(r, app, &mut vec![], &mounts) {
            for p in &paths {
                routes.push(Route {
                    f,
                    unit,
                    framework: Framework::Express,
                    method: method.clone(),
                    path: join(&prefix, p),
                })
            }
        }
    }
    routes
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
fn inline_action(n: &N) -> bool {
    let n = unwrap(n);
    if is_fn(n) {
        return directive(&n["body"], "use server");
    }
    kind(n) == "CallExpression" && items(&n["arguments"]).iter().any(inline_action)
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
        if (file_directive && (is_fn(v) || kind(v) == "CallExpression")) || inline_action(v) {
            out.fact(
                ix.file,
                e.unit,
                FactKey::ServerAction {
                    name: e.name.into(),
                },
                attr_map([("wrapper_chain", json!(wrappers(v, g.files[i].file)))]),
            )
        }
    }
}
