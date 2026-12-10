use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin, U},
    orm, outbound, routes,
};
use appintel_model::FactKey;
use serde_json::Map;
use std::collections::BTreeSet;

pub fn emit(g: &Graph, models: &BTreeSet<String>, out: &mut Sink) {
    let routes = routes::routes(g);
    let drizzle = g.files.iter().flat_map(|ix|ix.modules.values()).any(|m|matches!(m,crate::modules::Module::External(pkg) if pkg=="drizzle-orm" || pkg.starts_with("drizzle-orm/")));
    for r in &routes {
        out.fact(
            g.files[r.f].file,
            r.unit,
            FactKey::RouteHandler {
                framework: r.framework,
                method: r.method.as_str().into(),
                path: r.path.as_str().into(),
            },
            Map::new(),
        )
    }
    for (f, ix) in g.files.iter().enumerate() {
        for (unit, s, n) in &ix.imports {
            out.fact(
                ix.file,
                unit,
                FactKey::ImportResolution {
                    target: g.import_key(f, s, n).into(),
                },
                Map::new(),
            )
        }
        routes::actions(g, f, out);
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
                    ix.file,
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
            out.set_call_end(from, end(orm::outer_call(ix, tag)));
        }
        for &c in &ix.calls {
            let callee = unwrap(&c["callee"]);
            if let Some(target) = g.edge(f, callee) {
                out.fact(
                    ix.file,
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
            out.set_call_end(from, end(orm::outer_call(ix, c)));
            orm::table_fields(g, f, c, out);
        }
    }
}
