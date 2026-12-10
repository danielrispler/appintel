use crate::{
    Sink, access,
    ast::*,
    datastore,
    graph::{Graph, Origin, U},
    orm, outbound, retention, routes,
};
use appintel_model::FactKey;
use serde_json::Map;
use std::collections::BTreeSet;

pub fn emit(g: &Graph, models: &BTreeSet<String>, out: &mut Sink) {
    let routes = routes::routes(g);
    let drizzle = g.files.iter().flat_map(|ix|ix.modules.values()).any(|m|matches!(m,crate::modules::Module::External(pkg) if pkg=="drizzle-orm" || pkg.starts_with("drizzle-orm/")));
    for r in &routes {
        out.fact_in(
            &g.files[r.f],
            r.unit,
            FactKey::RouteHandler {
                framework: r.framework,
                method: r.method.as_str().into(),
                path: r.path.as_str().into(),
            },
            Map::new(),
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
        for &m in &ix.accesses {
            let is_env = match g.value(f, &m["object"]) {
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
            };
            if is_env {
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
            orm::site(g, f, tag, models, drizzle, out);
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
            orm::site(g, f, c, models, drizzle, out);
            outbound::outbound(g, f, c, &routes, out);
            let call = orm::outer_call(ix, c);
            out.set_call_end(from, end(call));
            out.set_orm_excludes(from, orm::excludes(g, f, call));
            access::call(g, f, c, out);
            retention::call(g, f, c, out);
            orm::table_fields(g, f, c, out);
        }
    }
}
