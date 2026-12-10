use crate::{
    Output,
    ast::*,
    graph::{Graph, Origin, U},
    index::is_fn,
    orm, outbound, routes, write_row,
};
use serde_json::json;
use std::{collections::BTreeSet, io};
pub fn emit(g: &Graph, models: &BTreeSet<String>, out: &mut Output) -> io::Result<()> {
    let routes = routes::routes(g);
    let drizzle = g.files.iter().flat_map(|ix|ix.modules.values()).any(|m|matches!(m,crate::modules::Module::External(pkg) if pkg=="drizzle-orm" || pkg.starts_with("drizzle-orm/")));
    for r in &routes {
        out.fact(
            g.files[r.f].file,
            "route_handler",
            r.unit,
            json!({"framework":r.framework,"method":r.method,"path":r.path}),
            json!({}),
        )?
    }
    for (f, ix) in g.files.iter().enumerate() {
        let mut defs = ix.defs.values().collect::<Vec<_>>();
        defs.sort_by_key(|d| start(d.unit));
        let implementations = defs
            .iter()
            .filter(|d| is_fn(d.value) && !d.value["body"].is_null())
            .map(|d| (d.q.as_str(), d.kind, d.receiver.as_str()))
            .collect::<BTreeSet<_>>();
        for d in &defs {
            let signature = is_fn(d.value) && d.value["body"].is_null();
            let role = if signature
                && implementations.contains(&(d.q.as_str(), d.kind, d.receiver.as_str()))
            {
                "overload_signature"
            } else if !signature && (is_fn(d.value) || d.kind == "class") {
                "implementation"
            } else {
                "declaration"
            };
            // Keep both the name unit and enclosing definition for the E1 chain join.
            let span = if !d.value.is_null()
                && start(d.value) <= start(d.unit)
                && end(d.value) >= end(d.unit)
            {
                ix.file.span(d.value)
            } else if let Some(p) = ix.parent(d.unit)
                && matches!(
                    kind(p),
                    "VariableDeclarator"
                        | "MethodDefinition"
                        | "PropertyDefinition"
                        | "Property"
                        | "AssignmentPattern"
                )
            {
                ix.file.span(p)
            } else {
                ix.file.span(d.unit)
            };
            let params = items(&d.value["params"])
                .iter()
                .map(|n| ix.file.span(n))
                .collect::<Vec<_>>();
            write_row(
                &mut out.decls,
                &json!({"repo":out.repo,"span":span,"name_span":ix.file.span(d.unit),"qualified_name":d.q,"kind":d.kind,"receiver":d.receiver,"decl_role":role,"parameters":params}),
            )?;
        }
        for (unit, s, n) in &ix.imports {
            out.fact(
                ix.file,
                "import_resolution",
                unit,
                json!({"target":g.import_key(f,s,n)}),
                json!({}),
            )?
        }
        routes::actions(g, f, out)?;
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
                    "env_key",
                    m,
                    json!({"name":if key.is_empty(){U}else{key}}),
                    json!({}),
                )?
            }
        }
        for &tag in &ix.tags {
            orm::site(g, f, tag, models, drizzle, out)?
        }
        for &c in &ix.calls {
            let callee = unwrap(&c["callee"]);
            if let Some(target) = g.edge(f, callee) {
                let scope = if target == U {
                    U
                } else if target.starts_with("ext:") {
                    "external"
                } else if target
                    .strip_prefix("repo:")
                    .and_then(|s| s.split_once('#'))
                    .is_some_and(|(p, _)| p == ix.file.path)
                {
                    "same_file"
                } else {
                    "cross_file"
                };
                let args = items(&c["arguments"])
                    .iter()
                    .map(|n| ix.file.span(n))
                    .collect::<Vec<_>>();
                out.fact(
                    ix.file,
                    "call_edge",
                    callee,
                    json!({"target":target}),
                    json!({"edge_scope":scope,"arguments":args}),
                )?;
            }
            orm::site(g, f, c, models, drizzle, out)?;
            outbound::outbound(g, f, c, &routes, out)?;
        }
    }
    Ok(())
}
