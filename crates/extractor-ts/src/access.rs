//! Access control and log sinks (`extractors-and-language-coverage.md` section 3,
//! "Access control and sinks"): auth guards,
//! Next.js middleware with its matchers, and log and telemetry calls.
use crate::{
    Sink,
    ast::*,
    attr_map,
    graph::{Graph, Origin, U},
    index::is_fn,
    routes::UseCall,
};
use appintel_model::{FactKey, Framework, KeyField, LogLibrary};
use serde_json::Map;

/// The package and operation of a call that checks authentication, by the
/// patterns found in the tuning repositories.
fn guard(o: &Origin) -> Option<(&str, &str)> {
    match o {
        // next-auth v5: `auth` from `const { auth } = NextAuth(...)`.
        Origin::Product {
            pkg,
            factory,
            member,
            ..
        } if pkg == "next-auth" && factory == "default" && member == "auth" => Some((pkg, member)),
        Origin::Ext(pkg, n) => {
            let op = n.strip_prefix("default.").unwrap_or(n);
            match (pkg.as_str(), op) {
                ("express-jwt", "default" | "expressjwt") | ("jsonwebtoken", "verify") => {
                    Some((pkg, op))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

const OTEL_API: &str = "@opentelemetry/api";
const SPAN_ATTRIBUTES: [&str; 3] = ["setAttribute", "setAttributes", "addEvent"];

/// The span a `tracer.startSpan(...)` call assigned to a local constant.
fn started_span(g: &Graph, f: usize, n: &N) -> bool {
    let ix = &g.files[f];
    let n = unwrap(n);
    let Some(b) = ix.file.bindings.get(&start(n)) else {
        return false;
    };
    let Some(d) = ix.defs.get(b) else {
        return false;
    };
    let value = unwrap(d.value);
    kind(n) == "Identifier"
        && d.field.is_empty()
        && !ix.file.reassigned.contains(b)
        && kind(value) == "CallExpression"
        && matches!(g.value(f, &value["callee"]), Origin::Product { pkg, factory, member, .. }
            if pkg == OTEL_API && factory.ends_with("getTracer") && member == "startSpan")
}

/// The library and operation of a log or telemetry call.
fn log_sink<'o>(g: &Graph, f: usize, callee: &N, o: &'o Origin) -> Option<(LogLibrary, &'o str)> {
    match o {
        Origin::Global(n) => n
            .strip_prefix("console.")
            .filter(|op| matches!(*op, "log" | "info" | "warn" | "error" | "debug" | "trace"))
            .map(|op| (LogLibrary::Console, op)),
        Origin::Product {
            pkg,
            factory,
            member,
            ..
        } => match pkg.as_str() {
            "pino"
                if matches!(factory.as_str(), "default" | "pino")
                    && matches!(
                        member.as_str(),
                        "trace" | "debug" | "info" | "warn" | "error" | "fatal"
                    ) =>
            {
                Some((LogLibrary::Pino, member))
            }
            // A span from `trace.getActiveSpan()` or `trace.getSpan(context)`.
            OTEL_API
                if matches!(factory.as_str(), "trace.getActiveSpan" | "trace.getSpan")
                    && SPAN_ATTRIBUTES.contains(&member.as_str()) =>
            {
                Some((LogLibrary::Opentelemetry, member))
            }
            "@opentelemetry/api-logs" if factory == "logs.getLogger" && member == "emit" => {
                Some((LogLibrary::Opentelemetry, member))
            }
            _ => None,
        },
        Origin::Unknown
            if kind(callee) == "MemberExpression"
                && SPAN_ATTRIBUTES.contains(&prop(callee))
                && started_span(g, f, &callee["object"]) =>
        {
            SPAN_ATTRIBUTES
                .iter()
                .find(|op| **op == prop(callee))
                .map(|op| (LogLibrary::Opentelemetry, *op))
        }
        _ => None,
    }
}

pub fn call<'a>(g: &Graph<'a>, f: usize, c: &'a N, uses: &[UseCall], out: &mut Sink) {
    let ix = &g.files[f];
    let callee = &c["callee"];
    let o = g.value(f, callee);
    if let Some((package, operation)) = guard(&o) {
        out.fact(
            ix,
            callee,
            FactKey::AccessGuard {
                package: package.into(),
                operation: operation.into(),
            },
            // The innermost `use` call the guard is written in, so a guard
            // registered after a route does not count for it (#140).
            uses.iter()
                .filter(|u| {
                    u.f == f && start(u.call) <= start(callee) && end(callee) <= end(u.call)
                })
                .min_by_key(|u| end(u.call) - start(u.call))
                .map(|u| attr_map([("registration", u.registration.clone())]))
                .unwrap_or_default(),
        );
    }
    if let Some((library, operation)) = log_sink(g, f, unwrap(callee), &o) {
        out.fact(
            ix,
            callee,
            FactKey::LogSink {
                library,
                operation: operation.into(),
            },
            Map::new(),
        );
        for arg in items(&c["arguments"]) {
            field_accesses(g, f, arg, &mut |access| {
                out.fact(
                    ix,
                    access,
                    FactKey::LogFieldAccess {
                        library,
                        operation: operation.into(),
                        path: format!("$.{}", prop(access)).into(),
                    },
                    Map::new(),
                );
            });
        }
    }
}

/// The property accesses written directly in a log argument: the argument
/// itself, object literal values, template interpolations and `+` operands.
/// Environment and library members are not data fields.
fn field_accesses<'a>(g: &Graph, f: usize, n: &'a N, found: &mut impl FnMut(&'a N)) {
    let n = unwrap(n);
    match kind(n) {
        "MemberExpression" => {
            let rooted_in_library = matches!(
                g.value(f, &n["object"]),
                Origin::Global(_) | Origin::Ext(..) | Origin::Space(_) | Origin::Product { .. }
            );
            if !rooted_in_library && !matches!(prop(n), "" | "length") {
                found(n);
            }
        }
        "ObjectExpression" => {
            for p in items(&n["properties"]) {
                field_accesses(
                    g,
                    f,
                    if kind(p) == "Property" {
                        &p["value"]
                    } else {
                        p
                    },
                    found,
                );
            }
        }
        "SpreadElement" => field_accesses(g, f, &n["argument"], found),
        "ArrayExpression" => {
            for e in items(&n["elements"]) {
                field_accesses(g, f, e, found);
            }
        }
        "TemplateLiteral" => {
            for e in items(&n["expressions"]) {
                field_accesses(g, f, e, found);
            }
        }
        "BinaryExpression" if n["operator"] == "+" => {
            field_accesses(g, f, &n["left"], found);
            field_accesses(g, f, &n["right"], found);
        }
        _ => {}
    }
}

/// One `config.matcher` entry: a path pattern, or an object with a `source`
/// pattern; anything not a string literal is unresolved.
fn matcher(n: &N) -> KeyField {
    let n = unwrap(n);
    let n = if kind(n) == "ObjectExpression" {
        unwrap(field(n, "source"))
    } else {
        n
    };
    match n["value"].as_str() {
        Some(pattern) if kind(n) == "Literal" => pattern.into(),
        _ => KeyField::unresolved(),
    }
}

/// Next.js middleware: a `middleware.*` file beside the App Router's `app`
/// directory (the project root or `src`) exporting `middleware` or a default.
/// Without `config.matcher` it runs on every route, so the matchers are empty.
pub fn middleware(g: &Graph, f: usize, out: &mut Sink) {
    let ix = &g.files[f];
    let (dir, file) = ix.file.path.rsplit_once('/').unwrap_or(("", &ix.file.path));
    if !crate::CODE_EXTENSIONS
        .iter()
        .any(|e| file.strip_suffix(e) == Some("middleware"))
    {
        return;
    }
    let app = if dir.is_empty() {
        "app/".to_owned()
    } else {
        format!("{dir}/app/")
    };
    if !g
        .files
        .iter()
        .any(|other| other.file.path.starts_with(&app))
    {
        return;
    }
    let Some(site) = ix
        .sites
        .iter()
        .find(|e| e.name == "middleware")
        .or_else(|| ix.sites.iter().find(|e| e.name == "default"))
    else {
        return;
    };
    let function = g.export_def(f, site.name).and_then(|(i, b)| {
        let value = unwrap(g.files[i].defs[&b].value);
        is_fn(value)
            .then(|| g.files[i].function_at(value))
            .flatten()
    });
    let matchers = match g.export_def(f, "config") {
        None => vec![],
        Some((i, b)) => {
            let config = unwrap(g.files[i].defs[&b].value);
            let m = unwrap(field(config, "matcher"));
            if kind(config) != "ObjectExpression" {
                vec![U.into()]
            } else if m.is_null() {
                vec![]
            } else if kind(m) == "ArrayExpression" {
                items(&m["elements"]).iter().map(matcher).collect()
            } else {
                vec![matcher(m)]
            }
        }
    };
    out.fact_in(
        ix,
        site.unit,
        FactKey::Middleware {
            framework: Framework::NextApp,
            matchers,
        },
        Map::new(),
        function,
    );
}
