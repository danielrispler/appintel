use crate::{
    Sink, access,
    ast::*,
    attr_map, datastore,
    graph::{Graph, Origin, U},
    orm, outbound, retention, routes, tls,
};
use appintel_model::{FactKey, Framework};
use serde_json::Map;
use std::collections::BTreeSet;

/// Whether `object` is the process environment: `process.env`,
/// `import.meta.env` or a `@t3-oss/env-*` environment.
pub(crate) fn is_env(g: &Graph, f: usize, object: &N) -> bool {
    match g.value(f, object) {
        Origin::Global(n) => matches!(n.as_str(), "process.env" | "import.meta.env"),
        Origin::Ext(p, n) => {
            matches!(p.as_str(), "process" | "node:process")
                && matches!(n.as_str(), "default.env" | "env")
        }
        Origin::Product {
            pkg,
            factory,
            member,
            ..
        } => pkg.starts_with("@t3-oss/env-") && factory == "createEnv" && member.is_empty(),
        _ => false,
    }
}

pub fn emit(g: &Graph, models: &BTreeSet<String>, out: &mut Sink) {
    let routes::Found { routes, uses } = routes::routes(g);
    let uses_drizzle = g.files.iter().flat_map(|ix|ix.modules.values()).any(|m|matches!(m,crate::modules::Module::External(pkg) if pkg=="drizzle-orm" || pkg.starts_with("drizzle-orm/")));
    let tables = uses_drizzle.then(|| orm::tables(g));
    for r in &routes {
        out.fact_in(
            &g.files[r.f],
            r.unit,
            FactKey::RouteHandler {
                framework: r.framework,
                method: r.method.as_str().into(),
                path: r.path.as_str().into(),
            },
            r.registration
                .iter()
                .map(|registration| ("registration".to_owned(), registration.clone()))
                .collect(),
            r.function
                .and_then(|(file, node)| g.files[file].function_at(node)),
        )
    }
    for (f, ix) in g.files.iter().enumerate() {
        // Definitions feed the structural index only (model section 5).
        let mut defs: Vec<_> = ix.defs.values().filter(|def| !def.q.is_empty()).collect();
        defs.sort_by_key(|def| (start(def.site), end(def.site)));
        for def in defs {
            out.fact(
                ix,
                def.site,
                FactKey::Definition {
                    symbol: def.q.as_str().into(),
                    kind: def.kind.into(),
                },
                Map::new(),
            )
        }
        for (unit, s, n) in &ix.imports {
            out.fact(
                ix,
                unit,
                FactKey::ImportResolution {
                    target: g.import_key(f, s, n).into(),
                },
                Map::new(),
            )
        }
        routes::actions(g, f, out);
        datastore::drizzle(g, f, out);
        access::middleware(g, f, out);
        for u in uses.iter().filter(|u| u.f == f) {
            out.fact(
                ix,
                u.call,
                FactKey::Middleware {
                    framework: Framework::Express,
                    matchers: u.matchers.iter().map(|m| m.as_str().into()).collect(),
                },
                attr_map([("registration", u.registration.clone())]),
            )
        }
        tls::disabled(g, f, out);
        for &m in &ix.accesses {
            if is_env(g, f, &m["object"]) {
                let key = prop(m);
                out.fact(
                    ix,
                    m,
                    FactKey::EnvKey {
                        name: if key.is_empty() { U } else { key }.into(),
                    },
                    Map::new(),
                )
            }
        }
        for &tag in &ix.tags {
            let from = out.len();
            orm::site(g, f, tag, models, tables.as_ref(), out);
            let call = orm::outer_call(ix, tag);
            out.set_call_end(from, end(call));
            out.set_orm_excludes(from, orm::excludes(g, f, call));
        }
        for &c in &ix.calls {
            let callee = unwrap(&c["callee"]);
            if let Some(target) = g.edge(f, callee) {
                out.fact(
                    ix,
                    callee,
                    FactKey::CallEdge {
                        target: target.into(),
                    },
                    Map::new(),
                );
            }
            let from = out.len();
            orm::site(g, f, c, models, tables.as_ref(), out);
            outbound::outbound(g, f, c, &routes, out);
            let call = orm::outer_call(ix, c);
            out.set_call_end(from, end(call));
            out.set_orm_excludes(from, orm::excludes(g, f, call));
            access::call(g, f, c, &uses, out);
            retention::call(g, f, c, out);
            orm::table_fields(g, f, c, out);
        }
    }
}
